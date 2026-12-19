// Package dives stores dive logs, media asset metadata (never the media itself), telemetry
// streams and video↔telemetry alignments synchronized from the desktop.
package dives

import (
	"encoding/json"
	"net/http"
	"strings"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Dive is a logged dive.
type Dive struct {
	entity.Base
	OwnerUserID      string    `db:"owner_user_id" json:"owner_user_id"`
	OrgID            *string   `db:"org_id" json:"org_id,omitempty"`
	DiveNumber       *int      `db:"dive_number" json:"dive_number,omitempty"`
	StartedAt        time.Time `db:"started_at" json:"started_at"`
	Timezone         string    `db:"timezone" json:"timezone"`
	SiteID           *string   `db:"site_id" json:"site_id,omitempty"`
	SiteName         *string   `db:"site_name" json:"site_name,omitempty"`
	SurfaceLatitude  *float64  `db:"surface_latitude" json:"surface_latitude,omitempty"`
	SurfaceLongitude *float64  `db:"surface_longitude" json:"surface_longitude,omitempty"`
	LocationSource   *string   `db:"location_source" json:"location_source,omitempty"`
	// Geom is maintained by a database trigger from the coordinates; never exposed.
	Geom *string `db:"geom" json:"-"`

	DurationS     *float64        `db:"duration_s" json:"duration_s,omitempty"`
	MaxDepthM     *float64        `db:"max_depth_m" json:"max_depth_m,omitempty"`
	AvgDepthM     *float64        `db:"avg_depth_m" json:"avg_depth_m,omitempty"`
	WaterTempC    *float64        `db:"water_temp_c" json:"water_temp_c,omitempty"`
	VisibilityM   *float64        `db:"visibility_m" json:"visibility_m,omitempty"`
	Current       *string         `db:"current" json:"current,omitempty"`
	Buddies       json.RawMessage `db:"buddies" json:"buddies"`
	Divemaster    *string         `db:"divemaster" json:"divemaster,omitempty"`
	OperatorName  *string         `db:"operator_name" json:"operator_name,omitempty"`
	OperatorOrgID *string         `db:"operator_org_id" json:"operator_org_id,omitempty"`
	Equipment     json.RawMessage `db:"equipment" json:"equipment"`
	Notes         string          `db:"notes" json:"notes"`
	Visibility    string          `db:"visibility" json:"visibility"`
	// FieldProvenance (field → source) is returned alongside the dive; stored separately.
	FieldProvenance   map[string]FieldSource `db:"-" json:"field_provenance,omitempty"`
	LocationPrecision string                 `db:"-" json:"location_precision,omitempty"`
}

// FieldSource records where a dive field came from.
type FieldSource struct {
	Source     string    `json:"source"`
	SourceRef  *string   `json:"source_ref,omitempty"`
	RecordedAt time.Time `json:"recorded_at"`
}

// Scope implements entity.Record.
func (d *Dive) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: d.OwnerUserID, Visibility: d.Visibility}
	if d.OrgID != nil {
		sc.OrgID = *d.OrgID
	}
	return sc
}

// Validate implements entity.Record.
func (d *Dive) Validate() error {
	var errs httpx.Errs
	if d.StartedAt.IsZero() {
		errs.Add("started_at", "is required")
	}
	if _, err := time.LoadLocation(d.Timezone); err != nil {
		errs.Add("timezone", "must be an IANA timezone name")
	}
	errs.Range("surface_latitude", d.SurfaceLatitude, -90, 90)
	errs.Range("surface_longitude", d.SurfaceLongitude, -180, 180)
	errs.Range("max_depth_m", d.MaxDepthM, 0, 350)
	errs.Range("avg_depth_m", d.AvgDepthM, 0, 350)
	errs.Range("water_temp_c", d.WaterTempC, -3, 45)
	if d.Current != nil {
		errs.OneOf("current", *d.Current, []string{"NONE", "LIGHT", "MODERATE", "STRONG"}, false)
	}
	errs.OneOf("visibility", d.Visibility, authz.Visibilities, false)
	for name, raw := range map[string]json.RawMessage{"buddies": d.Buddies, "equipment": d.Equipment} {
		if len(raw) > 0 && !json.Valid(raw) {
			errs.Add(name, "must be valid JSON")
		}
	}
	return errs.Err()
}

// MediaAsset is metadata about a video or image that lives on the diver's computer.
// Object keys refer to explicitly uploaded derivatives only.
type MediaAsset struct {
	entity.Base
	OwnerUserID    string     `db:"owner_user_id" json:"owner_user_id"`
	OrgID          *string    `db:"org_id" json:"org_id,omitempty"`
	DiveID         *string    `db:"dive_id" json:"dive_id,omitempty"`
	Kind           string     `db:"kind" json:"kind"`
	SHA256         string     `db:"sha256" json:"sha256"`
	FileName       string     `db:"file_name" json:"file_name"`
	FileSizeBytes  *int64     `db:"file_size_bytes" json:"file_size_bytes,omitempty"`
	Container      *string    `db:"container" json:"container,omitempty"`
	VideoCodec     *string    `db:"video_codec" json:"video_codec,omitempty"`
	AudioCodec     *string    `db:"audio_codec" json:"audio_codec,omitempty"`
	Width          *int       `db:"width" json:"width,omitempty"`
	Height         *int       `db:"height" json:"height,omitempty"`
	FpsNum         *int       `db:"fps_num" json:"fps_num,omitempty"`
	FpsDen         *int       `db:"fps_den" json:"fps_den,omitempty"`
	DurationS      *float64   `db:"duration_s" json:"duration_s,omitempty"`
	RecordedAt     *time.Time `db:"recorded_at" json:"recorded_at,omitempty"`
	CameraMake     *string    `db:"camera_make" json:"camera_make,omitempty"`
	CameraModel    *string    `db:"camera_model" json:"camera_model,omitempty"`
	Source         string     `db:"source" json:"source"`
	SourceRef      *string    `db:"source_ref" json:"source_ref,omitempty"`
	Visibility     string     `db:"visibility" json:"visibility"`
	ShareThumbnail bool       `db:"share_thumbnail" json:"share_thumbnail"`
	ShareClips     bool       `db:"share_clips" json:"share_clips"`
	ThumbnailKey   *string    `db:"thumbnail_key" json:"thumbnail_key,omitempty"`
	PreviewKey     *string    `db:"preview_key" json:"preview_key,omitempty"`
	OriginalKey    *string    `db:"original_key" json:"original_key,omitempty"`
}

// Scope implements entity.Record.
func (m *MediaAsset) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: m.OwnerUserID, Visibility: m.Visibility}
	if m.OrgID != nil {
		sc.OrgID = *m.OrgID
	}
	return sc
}

// Validate implements entity.Record.
func (m *MediaAsset) Validate() error {
	var errs httpx.Errs
	errs.OneOf("kind", m.Kind, []string{"VIDEO", "IMAGE"}, false)
	if len(m.SHA256) != 64 {
		errs.Add("sha256", "must be a 64-character hex digest")
	}
	errs.Require("file_name", m.FileName)
	errs.OneOf("source", m.Source, []string{"LOCAL_FILE", "GOOGLE_DRIVE"}, false)
	errs.OneOf("visibility", m.Visibility, authz.Visibilities, false)
	return errs.Err()
}

// TelemetryStream is a downsampled depth/temperature/position series for a dive.
type TelemetryStream struct {
	entity.Base
	OwnerUserID string          `db:"owner_user_id" json:"owner_user_id"`
	OrgID       *string         `db:"org_id" json:"org_id,omitempty"`
	DiveID      string          `db:"dive_id" json:"dive_id"`
	Source      string          `db:"source" json:"source"`
	DeviceMake  *string         `db:"device_make" json:"device_make,omitempty"`
	DeviceModel *string         `db:"device_model" json:"device_model,omitempty"`
	FileName    *string         `db:"file_name" json:"file_name,omitempty"`
	SampleCount int             `db:"sample_count" json:"sample_count"`
	StartedAt   *time.Time      `db:"started_at" json:"started_at,omitempty"`
	Samples     json.RawMessage `db:"samples" json:"samples"`
	Visibility  string          `db:"visibility" json:"visibility"`
}

// Scope implements entity.Record.
func (t *TelemetryStream) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: t.OwnerUserID, Visibility: t.Visibility}
	if t.OrgID != nil {
		sc.OrgID = *t.OrgID
	}
	return sc
}

// Validate implements entity.Record.
func (t *TelemetryStream) Validate() error {
	var errs httpx.Errs
	errs.Require("dive_id", t.DiveID)
	errs.OneOf("source", t.Source, []string{"DIVE_COMPUTER_FIT", "DIVE_COMPUTER_UDDF", "CSV", "GPMF", "MANUAL"}, false)
	if len(t.Samples) > 0 && !json.Valid(t.Samples) {
		errs.Add("samples", "must be valid JSON")
	}
	if len(t.Samples) > 2<<20 {
		errs.Add("samples", "must be downsampled to at most 2 MB")
	}
	errs.OneOf("visibility", t.Visibility, authz.Visibilities, false)
	return errs.Err()
}

// Alignment maps telemetry time onto one video's timeline.
type Alignment struct {
	MediaAssetID      string    `db:"media_asset_id" json:"media_asset_id"`
	TelemetryStreamID string    `db:"telemetry_stream_id" json:"telemetry_stream_id"`
	OffsetS           float64   `db:"offset_s" json:"offset_s"`
	Method            string    `db:"method" json:"method"`
	SetByUserID       *string   `db:"set_by_user_id" json:"set_by_user_id,omitempty"`
	UpdatedAt         time.Time `db:"updated_at" json:"updated_at"`
}

func ownerDefaults(p *auth.Principal, owner *string, vis *string) {
	if *owner == "" {
		*owner = p.UserID
	}
	if *vis == "" {
		*vis = authz.Private
	}
}

func ownsOrAdmin(p *auth.Principal, owner string) error {
	if p.UserID != owner && !p.IsAdmin() {
		return httpx.ErrForbidden
	}
	return nil
}

// Stores for this module.
var (
	DiveStore = &entity.Store[Dive, *Dive]{
		Table: "dives", Type: "dive", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *Dive) error { return ownsOrAdmin(p, in.OwnerUserID) },
		OnCreate: func(p *auth.Principal, in *Dive) {
			ownerDefaults(p, &in.OwnerUserID, &in.Visibility)
			if in.Timezone == "" {
				in.Timezone = "UTC"
			}
			if len(in.Buddies) == 0 {
				in.Buddies = json.RawMessage(`[]`)
			}
			if len(in.Equipment) == 0 {
				in.Equipment = json.RawMessage(`[]`)
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Dive) {
			in.OwnerUserID = existing.OwnerUserID
			if len(in.Buddies) == 0 {
				in.Buddies = existing.Buddies
			}
			if len(in.Equipment) == 0 {
				in.Equipment = existing.Equipment
			}
		},
		Redact: func(p *auth.Principal, d *Dive) {
			prec := authz.LocationPrecision(p, d.Scope())
			d.SurfaceLatitude, d.SurfaceLongitude = authz.Generalize(d.SurfaceLatitude, d.SurfaceLongitude, prec)
			d.LocationPrecision = map[authz.Precision]string{authz.PrecisionFull: "FULL", authz.PrecisionApproximate: "APPROXIMATE", authz.PrecisionNone: "NONE"}[prec]
		},
	}

	MediaStore = &entity.Store[MediaAsset, *MediaAsset]{
		Table: "media_assets", Type: "media_asset", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *MediaAsset) error { return ownsOrAdmin(p, in.OwnerUserID) },
		OnCreate: func(p *auth.Principal, in *MediaAsset) {
			ownerDefaults(p, &in.OwnerUserID, &in.Visibility)
			if in.Source == "" {
				in.Source = "LOCAL_FILE"
			}
			// Object keys are assigned by the media module after a consented upload, never
			// by clients.
			in.ThumbnailKey, in.PreviewKey, in.OriginalKey = nil, nil, nil
		},
		OnUpdate: func(_ *auth.Principal, existing, in *MediaAsset) {
			in.OwnerUserID = existing.OwnerUserID
			in.ThumbnailKey, in.PreviewKey, in.OriginalKey = existing.ThumbnailKey, existing.PreviewKey, existing.OriginalKey
		},
	}

	TelemetryStore = &entity.Store[TelemetryStream, *TelemetryStream]{
		Table: "telemetry_streams", Type: "telemetry_stream", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *TelemetryStream) error { return ownsOrAdmin(p, in.OwnerUserID) },
		OnCreate: func(p *auth.Principal, in *TelemetryStream) {
			ownerDefaults(p, &in.OwnerUserID, &in.Visibility)
			if len(in.Samples) == 0 {
				in.Samples = json.RawMessage(`[]`)
			}
			in.SampleCount = countSamples(in.Samples)
		},
		OnUpdate: func(_ *auth.Principal, existing, in *TelemetryStream) {
			in.OwnerUserID = existing.OwnerUserID
			if len(in.Samples) == 0 {
				in.Samples = existing.Samples
			}
			in.SampleCount = countSamples(in.Samples)
		},
	}
)

func countSamples(raw json.RawMessage) int {
	var arr []json.RawMessage
	if json.Unmarshal(raw, &arr) == nil {
		return len(arr)
	}
	return 0
}

// Handler serves dives, media assets and telemetry.
type Handler struct {
	DB postgres.Querier
}

// Routes mounts the module.
func (h *Handler) Routes(r chi.Router) {
	dives := &entity.Handlers[Dive, *Dive]{Store: DiveStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			if v := r.URL.Query().Get("owner_user_id"); v != "" {
				q.Where1("owner_user_id = ?", v)
			}
			if v := r.URL.Query().Get("site_id"); v != "" {
				q.Where1("site_id = ?", v)
			}
			if r.URL.Query().Get("mine") == "true" {
				p := auth.FromContext(r.Context())
				if p == nil {
					return httpx.ErrUnauthorized
				}
				q.Where1("owner_user_id = ?", p.UserID)
			}
			from, err := httpx.QueryTime(r, "from")
			if err != nil {
				return err
			}
			if from != nil {
				q.Where1("started_at >= ?", *from)
			}
			to, err := httpx.QueryTime(r, "to")
			if err != nil {
				return err
			}
			if to != nil {
				q.Where1("started_at < ?", *to)
			}
			q.OrderBy = "started_at DESC, id DESC"
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Dive, created bool) {
			ev := "EDITED"
			if created {
				ev = "CREATED"
			}
			provenance.UserEvent(r.Context(), h.DB, p, "dive", rec.ID, ev, nil)
		}}
	r.Route("/dives", func(r chi.Router) {
		r.Get("/", dives.List)
		r.Post("/", dives.Create)
		r.Get("/{id}", h.getDive)
		r.Put("/{id}", dives.Put)
		r.Patch("/{id}", dives.Patch)
		r.Delete("/{id}", dives.Delete)
		r.Put("/{id}/field-provenance", h.putFieldProvenance)
		r.Get("/{id}/media", h.diveMedia)
		r.Get("/{id}/telemetry", h.diveTelemetry)
	})

	media := &entity.Handlers[MediaAsset, *MediaAsset]{Store: MediaStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			if v := r.URL.Query().Get("dive_id"); v != "" {
				q.Where1("dive_id = ?", v)
			}
			if v := r.URL.Query().Get("sha256"); v != "" {
				q.Where1("sha256 = ?", strings.ToLower(v))
			}
			if r.URL.Query().Get("mine") == "true" {
				p := auth.FromContext(r.Context())
				if p == nil {
					return httpx.ErrUnauthorized
				}
				q.Where1("owner_user_id = ?", p.UserID)
			}
			return nil
		}}
	r.Route("/media-assets", func(r chi.Router) {
		media.Mount(r)
		r.Get("/{id}/alignments", h.alignments)
		r.Put("/{id}/alignments/{stream_id}", h.putAlignment)
	})

	telemetry := &entity.Handlers[TelemetryStream, *TelemetryStream]{Store: TelemetryStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			if v := r.URL.Query().Get("dive_id"); v != "" {
				q.Where1("dive_id = ?", v)
			}
			return nil
		}}
	r.Route("/telemetry-streams", telemetry.Mount)
}

func (h *Handler) getDive(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	d, err := DiveStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	rows, err := h.DB.Query(r.Context(), `SELECT field, source, source_ref, recorded_at FROM dive_field_provenance WHERE dive_id = $1`, d.ID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	defer rows.Close()
	d.FieldProvenance = map[string]FieldSource{}
	for rows.Next() {
		var f string
		var fs FieldSource
		if err := rows.Scan(&f, &fs.Source, &fs.SourceRef, &fs.RecordedAt); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		d.FieldProvenance[f] = fs
	}
	httpx.WriteJSON(w, http.StatusOK, d)
}

var diveFields = []string{"started_at", "timezone", "site_id", "site_name", "surface_latitude", "surface_longitude", "duration_s",
	"max_depth_m", "avg_depth_m", "water_temp_c", "visibility_m", "current", "buddies", "divemaster", "operator_name", "equipment", "notes"}
var fieldSources = []string{"MANUAL", "VIDEO_METADATA", "GPMF", "DIVE_COMPUTER_FIT", "DIVE_COMPUTER_UDDF", "CSV", "AI"}

// putFieldProvenance replaces the provenance map for a dive the caller may write.
func (h *Handler) putFieldProvenance(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	d, err := DiveStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.CanWrite(p, d.Scope()) {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	var in map[string]FieldSource
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var errs httpx.Errs
	for field, fs := range in {
		errs.OneOf("field", field, diveFields, false)
		errs.OneOf(field+".source", fs.Source, fieldSources, false)
	}
	if err := errs.Err(); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if _, err := h.DB.Exec(r.Context(), `DELETE FROM dive_field_provenance WHERE dive_id = $1`, d.ID); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	for field, fs := range in {
		at := fs.RecordedAt
		if at.IsZero() {
			at = time.Now().UTC()
		}
		if _, err := h.DB.Exec(r.Context(), `INSERT INTO dive_field_provenance (dive_id, field, source, source_ref, recorded_at) VALUES ($1,$2,$3,$4,$5)`,
			d.ID, field, fs.Source, fs.SourceRef, at); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
	}
	provenance.UserEvent(r.Context(), h.DB, p, "dive", d.ID, "EDITED", map[string]any{"field_provenance": in})
	httpx.WriteJSON(w, http.StatusOK, in)
}

func (h *Handler) diveMedia(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if _, err := DiveStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id")); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	page, err := httpx.ParsePage(r)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	q := entity.Query{Page: page, OrderBy: "recorded_at ASC NULLS LAST, id ASC"}
	q.Where1("dive_id = ?", chi.URLParam(r, "id"))
	list, err := MediaStore.List(r.Context(), h.DB, p, q)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, list)
}

func (h *Handler) diveTelemetry(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if _, err := DiveStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id")); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	page, err := httpx.ParsePage(r)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	q := entity.Query{Page: page}
	q.Where1("dive_id = ?", chi.URLParam(r, "id"))
	list, err := TelemetryStore.List(r.Context(), h.DB, p, q)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, list)
}

func (h *Handler) alignments(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if _, err := MediaStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id")); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	items, err := postgres.Many[Alignment](r.Context(), h.DB, `SELECT * FROM media_telemetry_alignments WHERE media_asset_id = $1`, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": items})
}

type putAlignment struct {
	OffsetS float64 `json:"offset_s"`
	Method  string  `json:"method"`
}

func (h *Handler) putAlignment(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	m, err := MediaStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.CanWrite(p, m.Scope()) {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	if _, err := TelemetryStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "stream_id")); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var in putAlignment
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var errs httpx.Errs
	errs.OneOf("method", in.Method, []string{"AUTO_CLOCK", "MANUAL"}, false)
	if err := errs.Err(); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	a := Alignment{MediaAssetID: m.ID, TelemetryStreamID: chi.URLParam(r, "stream_id"), OffsetS: in.OffsetS, Method: in.Method, SetByUserID: &p.UserID, UpdatedAt: time.Now().UTC()}
	if _, err := h.DB.Exec(r.Context(), `INSERT INTO media_telemetry_alignments (media_asset_id, telemetry_stream_id, offset_s, method, set_by_user_id, updated_at)
		VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (media_asset_id, telemetry_stream_id) DO UPDATE SET offset_s = EXCLUDED.offset_s, method = EXCLUDED.method, set_by_user_id = EXCLUDED.set_by_user_id, updated_at = EXCLUDED.updated_at`,
		a.MediaAssetID, a.TelemetryStreamID, a.OffsetS, a.Method, a.SetByUserID, a.UpdatedAt); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	provenance.UserEvent(r.Context(), h.DB, p, "media_asset", m.ID, "EDITED", map[string]any{"alignment": a})
	httpx.WriteJSON(w, http.StatusOK, a)
}
