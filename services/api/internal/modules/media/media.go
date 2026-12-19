// Package media issues pre-signed object-storage URLs for explicitly shared derivatives of
// media assets. The API never receives or processes video bytes. Original videos require a
// separate, explicit per-item consent flag and are never uploaded automatically.
package media

import (
	"context"
	"fmt"
	"net/http"
	"path"
	"strings"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/dives"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/platform/ids"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Signer is implemented by platform/s3.Client.
type Signer interface {
	PresignPut(ctx context.Context, key, contentType string, size int64, ttl time.Duration) (string, http.Header, error)
	PresignGet(ctx context.Context, key string, ttl time.Duration) (string, error)
	Head(ctx context.Context, key string) (int64, bool, error)
}

// Limits per derivative. Originals are allowed but bounded; thumbnails and previews small.
var limits = map[string]struct {
	maxBytes int64
	types    []string
}{
	"THUMBNAIL":    {2 << 20, []string{"image/jpeg", "image/png", "image/webp"}},
	"PREVIEW_CLIP": {200 << 20, []string{"video/mp4", "video/quicktime", "video/webm"}},
	"ORIGINAL":     {64 << 30, []string{"video/mp4", "video/quicktime", "video/x-msvideo", "video/webm", "image/jpeg", "image/png"}},
}

// Upload records one consented upload.
type Upload struct {
	ID           string     `db:"id" json:"id"`
	MediaAssetID string     `db:"media_asset_id" json:"media_asset_id"`
	OwnerUserID  string     `db:"owner_user_id" json:"owner_user_id"`
	Derivative   string     `db:"derivative" json:"derivative"`
	ObjectKey    string     `db:"object_key" json:"object_key"`
	ContentType  string     `db:"content_type" json:"content_type"`
	SizeBytes    int64      `db:"size_bytes" json:"size_bytes"`
	ConsentedAt  time.Time  `db:"consented_at" json:"consented_at"`
	UploadedAt   *time.Time `db:"uploaded_at" json:"uploaded_at,omitempty"`
	CreatedAt    time.Time  `db:"created_at" json:"created_at"`
}

// Handler serves media upload/download endpoints.
type Handler struct {
	DB     postgres.Querier
	Signer Signer // nil when object storage is not configured
	TTL    time.Duration
}

// Routes mounts under /media-assets/{id}/...
func (h *Handler) Routes(r chi.Router) {
	r.Post("/media-assets/{id}/uploads", h.createUpload)
	r.Post("/media-assets/{id}/uploads/{upload_id}/complete", h.completeUpload)
	r.Get("/media-assets/{id}/uploads", h.listUploads)
	r.Get("/media-assets/{id}/derivatives/{derivative}/url", h.downloadURL)
}

type createUploadRequest struct {
	Derivative  string `json:"derivative"`
	ContentType string `json:"content_type"`
	SizeBytes   int64  `json:"size_bytes"`
	// Consent must be true: the user explicitly chose to share this derivative.
	Consent bool `json:"consent"`
	// ConsentOriginal must additionally be true for ORIGINAL uploads.
	ConsentOriginal bool `json:"consent_original,omitempty"`
}

type createUploadResponse struct {
	Upload    Upload            `json:"upload"`
	UploadURL string            `json:"upload_url"`
	Method    string            `json:"method"`
	Headers   map[string]string `json:"headers"`
	ExpiresAt time.Time         `json:"expires_at"`
}

func (h *Handler) createUpload(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	asset, err := dives.MediaStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.IsOwner(p, asset.Scope()) && !p.IsAdmin() {
		httpx.WriteError(w, r, httpx.ErrForbidden) // only the owner can consent to sharing media
		return
	}
	var in createUploadRequest
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var errs httpx.Errs
	lim, ok := limits[in.Derivative]
	if !ok {
		errs.Add("derivative", "must be THUMBNAIL, PREVIEW_CLIP or ORIGINAL")
	}
	if !in.Consent {
		errs.Add("consent", "must be true: sharing media requires explicit consent")
	}
	if in.Derivative == "ORIGINAL" && !in.ConsentOriginal {
		errs.Add("consent_original", "must be true to upload an original video")
	}
	if ok {
		if in.SizeBytes <= 0 || in.SizeBytes > lim.maxBytes {
			errs.Add("size_bytes", fmt.Sprintf("must be between 1 and %d bytes", lim.maxBytes))
		}
		if !contains(lim.types, in.ContentType) {
			errs.Add("content_type", "must be one of "+strings.Join(lim.types, ", "))
		}
	}
	if err := errs.Err(); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if h.Signer == nil {
		httpx.WriteError(w, r, fmt.Errorf("%w: object storage is not configured", httpx.ErrUpstream))
		return
	}

	up := Upload{
		ID: ids.New(), MediaAssetID: asset.ID, OwnerUserID: asset.OwnerUserID, Derivative: in.Derivative,
		ObjectKey:   path.Join("users", asset.OwnerUserID, "media", asset.ID, strings.ToLower(in.Derivative)+ext(in.ContentType)),
		ContentType: in.ContentType, SizeBytes: in.SizeBytes, ConsentedAt: time.Now().UTC(), CreatedAt: time.Now().UTC(),
	}
	url, headers, err := h.Signer.PresignPut(r.Context(), up.ObjectKey, up.ContentType, up.SizeBytes, h.TTL)
	if err != nil {
		httpx.WriteError(w, r, fmt.Errorf("%w: %v", httpx.ErrUpstream, err))
		return
	}
	if _, err := h.DB.Exec(r.Context(), `INSERT INTO media_uploads (id, media_asset_id, owner_user_id, derivative, object_key, content_type, size_bytes, consented_at, created_at)
		VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)`, up.ID, up.MediaAssetID, up.OwnerUserID, up.Derivative, up.ObjectKey, up.ContentType, up.SizeBytes, up.ConsentedAt, up.CreatedAt); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	provenance.UserEvent(r.Context(), h.DB, p, "media_asset", asset.ID, "EDITED",
		map[string]any{"upload_consented": up.Derivative, "upload_id": up.ID})
	hdrs := map[string]string{"Content-Type": in.ContentType}
	for k, v := range headers {
		if len(v) > 0 && !strings.EqualFold(k, "host") {
			hdrs[k] = v[0]
		}
	}
	httpx.WriteJSON(w, http.StatusCreated, createUploadResponse{Upload: up, UploadURL: url, Method: http.MethodPut, Headers: hdrs, ExpiresAt: time.Now().Add(h.TTL).UTC()})
}

// completeUpload verifies the object exists and links it to the asset.
func (h *Handler) completeUpload(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	up, err := postgres.One[Upload](r.Context(), h.DB, `SELECT * FROM media_uploads WHERE id = $1 AND media_asset_id = $2`, chi.URLParam(r, "upload_id"), chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if up.OwnerUserID != p.UserID && !p.IsAdmin() {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	if h.Signer == nil {
		httpx.WriteError(w, r, fmt.Errorf("%w: object storage is not configured", httpx.ErrUpstream))
		return
	}
	size, exists, err := h.Signer.Head(r.Context(), up.ObjectKey)
	if err != nil {
		httpx.WriteError(w, r, fmt.Errorf("%w: %v", httpx.ErrUpstream, err))
		return
	}
	if !exists {
		httpx.WriteError(w, r, fmt.Errorf("%w: object has not been uploaded yet", httpx.ErrUnprocessable))
		return
	}
	if size != up.SizeBytes {
		httpx.WriteError(w, r, fmt.Errorf("%w: uploaded size %d does not match declared %d", httpx.ErrUnprocessable, size, up.SizeBytes))
		return
	}
	now := time.Now().UTC()
	col := map[string]string{"THUMBNAIL": "thumbnail_key", "PREVIEW_CLIP": "preview_key", "ORIGINAL": "original_key"}[up.Derivative]
	if _, err := h.DB.Exec(r.Context(), `UPDATE media_uploads SET uploaded_at = $2 WHERE id = $1`, up.ID, now); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if _, err := h.DB.Exec(r.Context(), fmt.Sprintf(`UPDATE media_assets SET %s = $2, updated_at = now() WHERE id = $1`, col), up.MediaAssetID, up.ObjectKey); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	up.UploadedAt = &now
	provenance.UserEvent(r.Context(), h.DB, p, "media_asset", up.MediaAssetID, "EDITED",
		map[string]any{"upload_completed": up.Derivative, "object_key": up.ObjectKey, "size_bytes": size})
	httpx.WriteJSON(w, http.StatusOK, up)
}

func (h *Handler) listUploads(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	asset, err := dives.MediaStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.IsOwner(p, asset.Scope()) && !p.IsAdmin() {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	items, err := postgres.Many[Upload](r.Context(), h.DB, `SELECT * FROM media_uploads WHERE media_asset_id = $1 ORDER BY created_at`, asset.ID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": items})
}

// downloadURL mints a signed GET for a derivative the viewer may see. Originals are only ever
// returned to their owner.
func (h *Handler) downloadURL(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	asset, err := dives.MediaStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var key *string
	switch strings.ToUpper(chi.URLParam(r, "derivative")) {
	case "THUMBNAIL":
		key = asset.ThumbnailKey
	case "PREVIEW_CLIP":
		key = asset.PreviewKey
	case "ORIGINAL":
		if !authz.IsOwner(p, asset.Scope()) && !p.IsAdmin() {
			httpx.WriteError(w, r, httpx.ErrForbidden)
			return
		}
		key = asset.OriginalKey
	default:
		httpx.WriteError(w, r, httpx.Invalid("derivative", "must be THUMBNAIL, PREVIEW_CLIP or ORIGINAL"))
		return
	}
	if key == nil {
		httpx.WriteError(w, r, httpx.ErrNotFound)
		return
	}
	if h.Signer == nil {
		httpx.WriteError(w, r, fmt.Errorf("%w: object storage is not configured", httpx.ErrUpstream))
		return
	}
	url, err := h.Signer.PresignGet(r.Context(), *key, h.TTL)
	if err != nil {
		httpx.WriteError(w, r, fmt.Errorf("%w: %v", httpx.ErrUpstream, err))
		return
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"url": url, "expires_at": time.Now().Add(h.TTL).UTC()})
}

func ext(contentType string) string {
	switch contentType {
	case "image/jpeg":
		return ".jpg"
	case "image/png":
		return ".png"
	case "image/webp":
		return ".webp"
	case "video/mp4":
		return ".mp4"
	case "video/quicktime":
		return ".mov"
	case "video/webm":
		return ".webm"
	case "video/x-msvideo":
		return ".avi"
	}
	return ""
}

func contains(xs []string, s string) bool {
	for _, x := range xs {
		if x == s {
			return true
		}
	}
	return false
}
