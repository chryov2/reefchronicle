// Package analysis stores desktop-derived analysis results: encounters, video tracks and
// append-only taxonomic identifications, plus the Marine Life Passport aggregation.
// Nothing here runs inference; all AI output arrives from the desktop with provenance.
package analysis

import (
	"encoding/json"
	"fmt"
	"math"
	"net/http"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/platform/postgres"
)

// VerificationStates in order of trust.
var VerificationStates = []string{"AI_UNVERIFIED", "USER_CONFIRMED", "COMMUNITY_REVIEWED", "EXPERT_VERIFIED", "REJECTED"}

// Encounter groups the tracks of one organism or feature in one dive video.
type Encounter struct {
	entity.Base
	OwnerUserID       string     `db:"owner_user_id" json:"owner_user_id"`
	OrgID             *string    `db:"org_id" json:"org_id,omitempty"`
	DiveID            string     `db:"dive_id" json:"dive_id"`
	MediaAssetID      *string    `db:"media_asset_id" json:"media_asset_id,omitempty"`
	Kind              string     `db:"kind" json:"kind"`
	PrimaryTrackID    *string    `db:"primary_track_id" json:"primary_track_id,omitempty"`
	StartS            *float64   `db:"start_s" json:"start_s,omitempty"`
	EndS              *float64   `db:"end_s" json:"end_s,omitempty"`
	Category          *string    `db:"category" json:"category,omitempty"`
	ThumbnailKey      *string    `db:"thumbnail_key" json:"thumbnail_key,omitempty"`
	Notes             string     `db:"notes" json:"notes"`
	VerificationState string     `db:"verification_state" json:"verification_state"`
	Visibility        string     `db:"visibility" json:"visibility"`
	PassportAddedAt   *time.Time `db:"passport_added_at" json:"passport_added_at,omitempty"`
}

// Scope implements entity.Record.
func (e *Encounter) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: e.OwnerUserID, Visibility: e.Visibility}
	if e.OrgID != nil {
		sc.OrgID = *e.OrgID
	}
	return sc
}

// Validate implements entity.Record.
func (e *Encounter) Validate() error {
	var errs httpx.Errs
	errs.Require("dive_id", e.DiveID)
	errs.OneOf("kind", e.Kind, []string{"ANIMAL_SIGHTING", "REEF_FEATURE", "DIVER", "DEBRIS", "OTHER"}, false)
	errs.OneOf("verification_state", e.VerificationState, VerificationStates, false)
	errs.OneOf("visibility", e.Visibility, authz.Visibilities, false)
	if e.StartS != nil && e.EndS != nil && *e.EndS < *e.StartS {
		errs.Add("end_s", "must not be before start_s")
	}
	return errs.Err()
}

// Track is an object followed through one video. Full masks stay on the desktop; Keyframes
// carries a bounded, downsampled outline for remote overlays.
type Track struct {
	entity.Base
	OwnerUserID       string          `db:"owner_user_id" json:"owner_user_id"`
	OrgID             *string         `db:"org_id" json:"org_id,omitempty"`
	MediaAssetID      string          `db:"media_asset_id" json:"media_asset_id"`
	AnalysisRunID     *string         `db:"analysis_run_id" json:"analysis_run_id,omitempty"`
	EncounterID       *string         `db:"encounter_id" json:"encounter_id,omitempty"`
	Category          *string         `db:"category" json:"category,omitempty"`
	StartS            *float64        `db:"start_s" json:"start_s,omitempty"`
	EndS              *float64        `db:"end_s" json:"end_s,omitempty"`
	FrameCount        *int            `db:"frame_count" json:"frame_count,omitempty"`
	Confidence        *float64        `db:"confidence" json:"confidence,omitempty"`
	TrackingQuality   *string         `db:"tracking_quality" json:"tracking_quality,omitempty"`
	Origin            string          `db:"origin" json:"origin"`
	BboxFirst         json.RawMessage `db:"bbox_first" json:"bbox_first,omitempty"`
	Keyframes         json.RawMessage `db:"keyframes" json:"keyframes,omitempty"`
	ShapeDescriptor   json.RawMessage `db:"shape_descriptor" json:"shape_descriptor,omitempty"`
	ModelManifest     json.RawMessage `db:"model_manifest" json:"model_manifest,omitempty"`
	Mock              bool            `db:"mock" json:"mock"`
	VerificationState string          `db:"verification_state" json:"verification_state"`
	Visibility        string          `db:"visibility" json:"visibility"`
}

// Scope implements entity.Record.
func (t *Track) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: t.OwnerUserID, Visibility: t.Visibility}
	if t.OrgID != nil {
		sc.OrgID = *t.OrgID
	}
	return sc
}

// Validate implements entity.Record.
func (t *Track) Validate() error {
	var errs httpx.Errs
	errs.Require("media_asset_id", t.MediaAssetID)
	errs.OneOf("origin", t.Origin, []string{"AUTO", "MANUAL", "CORRECTED"}, false)
	if t.TrackingQuality != nil {
		errs.OneOf("tracking_quality", *t.TrackingQuality, []string{"GOOD", "UNCERTAIN", "LOST"}, false)
	}
	errs.Range("confidence", t.Confidence, 0, 1)
	errs.OneOf("verification_state", t.VerificationState, VerificationStates, false)
	errs.OneOf("visibility", t.Visibility, authz.Visibilities, false)
	for name, raw := range map[string]json.RawMessage{"bbox_first": t.BboxFirst, "shape_descriptor": t.ShapeDescriptor, "model_manifest": t.ModelManifest} {
		if len(raw) > 0 && !json.Valid(raw) {
			errs.Add(name, "must be valid JSON")
		}
	}
	if msg := validateKeyframes(t.Keyframes); msg != "" {
		errs.Add("keyframes", msg)
	}
	return errs.Err()
}

// Keyframe limits keep synced geometry small: the desktop downsamples to fit.
const (
	MaxKeyframes        = 1200
	MaxKeyframeVertices = 64
	MaxKeyframesBytes   = 512 << 10
)

type keyframe struct {
	TS      *float64    `json:"t_s"`
	Bbox    []float64   `json:"bbox"`
	Polygon [][]float64 `json:"polygon"`
	Visible *bool       `json:"visible"`
}

// validateKeyframes returns "" when raw is empty or a well-formed keyframe list: ordered
// times, normalized [x, y, w, h] boxes and polygons within the size limits.
func validateKeyframes(raw json.RawMessage) string {
	if len(raw) == 0 || string(raw) == "null" {
		return ""
	}
	if len(raw) > MaxKeyframesBytes {
		return fmt.Sprintf("must be at most %d bytes", MaxKeyframesBytes)
	}
	var kfs []keyframe
	if err := json.Unmarshal(raw, &kfs); err != nil {
		return "must be an array of {t_s, bbox, polygon?, visible?}"
	}
	if len(kfs) > MaxKeyframes {
		return fmt.Sprintf("must have at most %d entries", MaxKeyframes)
	}
	norm := func(v float64) bool { return v >= -0.01 && v <= 1.01 }
	prev := math.Inf(-1)
	for i, k := range kfs {
		if k.TS == nil || *k.TS < prev {
			return fmt.Sprintf("entry %d: t_s missing or not ascending", i)
		}
		prev = *k.TS
		if len(k.Bbox) != 4 {
			return fmt.Sprintf("entry %d: bbox must be [x, y, w, h]", i)
		}
		for _, v := range k.Bbox {
			if !norm(v) {
				return fmt.Sprintf("entry %d: bbox must be normalized to [0,1]", i)
			}
		}
		if len(k.Polygon) > MaxKeyframeVertices {
			return fmt.Sprintf("entry %d: polygon has more than %d vertices", i, MaxKeyframeVertices)
		}
		for _, p := range k.Polygon {
			if len(p) != 2 || !norm(p[0]) || !norm(p[1]) {
				return fmt.Sprintf("entry %d: polygon points must be normalized [x, y]", i)
			}
		}
	}
	return ""
}

// Identification is one taxonomic claim about a subject. Append-only: corrections create a
// new row that supersedes the previous one.
type Identification struct {
	entity.Base
	OwnerUserID       string          `db:"owner_user_id" json:"owner_user_id"`
	OrgID             *string         `db:"org_id" json:"org_id,omitempty"`
	SubjectType       string          `db:"subject_type" json:"subject_type"`
	SubjectID         string          `db:"subject_id" json:"subject_id"`
	TaxonID           *string         `db:"taxon_id" json:"taxon_id,omitempty"`
	Ranks             json.RawMessage `db:"ranks" json:"ranks"`
	DisplayName       string          `db:"display_name" json:"display_name"`
	DisplayRank       *string         `db:"display_rank" json:"display_rank,omitempty"`
	Alternatives      json.RawMessage `db:"alternatives" json:"alternatives"`
	Source            string          `db:"source" json:"source"`
	ProvenanceEventID *string         `db:"provenance_event_id" json:"provenance_event_id,omitempty"`
	VerificationState string          `db:"verification_state" json:"verification_state"`
	CreatedByUserID   *string         `db:"created_by_user_id" json:"created_by_user_id,omitempty"`
	SupersedesID      *string         `db:"supersedes_id" json:"supersedes_id,omitempty"`
	Visibility        string          `db:"-" json:"-"`
}

// Scope implements entity.Record. Identifications inherit their owner's visibility choice
// via the subject; standalone reads are owner/org gated.
func (i *Identification) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: i.OwnerUserID, Visibility: authz.Private}
	if i.OrgID != nil {
		sc.OrgID = *i.OrgID
		sc.Visibility = authz.OrganizationOnly
	}
	return sc
}

// Validate implements entity.Record.
func (i *Identification) Validate() error {
	var errs httpx.Errs
	errs.OneOf("subject_type", i.SubjectType, []string{"ENCOUNTER", "TRACK", "OBSERVATION"}, false)
	errs.Require("subject_id", i.SubjectID)
	errs.Require("display_name", i.DisplayName)
	errs.OneOf("source", i.Source, []string{"AI", "USER", "REVIEWER"}, false)
	errs.OneOf("verification_state", i.VerificationState, VerificationStates, false)
	if i.Source == "AI" && i.VerificationState != "AI_UNVERIFIED" {
		errs.Add("verification_state", "AI identifications must start as AI_UNVERIFIED")
	}
	for name, raw := range map[string]json.RawMessage{"ranks": i.Ranks, "alternatives": i.Alternatives} {
		if len(raw) > 0 && !json.Valid(raw) {
			errs.Add(name, "must be valid JSON")
		}
	}
	return errs.Err()
}

func ownsOrAdmin(p *auth.Principal, owner string) error {
	if p.UserID != owner && !p.IsAdmin() {
		return httpx.ErrForbidden
	}
	return nil
}

// Stores.
var (
	EncounterStore = &entity.Store[Encounter, *Encounter]{
		Table: "encounters", Type: "encounter", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *Encounter) error { return ownsOrAdmin(p, in.OwnerUserID) },
		OnCreate: func(p *auth.Principal, in *Encounter) {
			if in.OwnerUserID == "" {
				in.OwnerUserID = p.UserID
			}
			if in.Kind == "" {
				in.Kind = "ANIMAL_SIGHTING"
			}
			if in.VerificationState == "" {
				in.VerificationState = "AI_UNVERIFIED"
			}
			if in.Visibility == "" {
				in.Visibility = authz.Private
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Encounter) { in.OwnerUserID = existing.OwnerUserID },
	}
	TrackStore = &entity.Store[Track, *Track]{
		Table: "video_tracks", Type: "video_track", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *Track) error { return ownsOrAdmin(p, in.OwnerUserID) },
		OnCreate: func(p *auth.Principal, in *Track) {
			if in.OwnerUserID == "" {
				in.OwnerUserID = p.UserID
			}
			if in.Origin == "" {
				in.Origin = "AUTO"
			}
			if in.VerificationState == "" {
				in.VerificationState = "AI_UNVERIFIED"
			}
			if in.Visibility == "" {
				in.Visibility = authz.Private
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Track) { in.OwnerUserID = existing.OwnerUserID },
	}
	// IdentificationStore only creates; updates are rejected (append-only).
	IdentificationStore = &entity.Store[Identification, *Identification]{
		Table: "taxonomic_identifications", Type: "taxonomic_identification", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *Identification) error { return ownsOrAdmin(p, in.OwnerUserID) },
		CanUpdate: func(*auth.Principal, *Identification, *Identification) error {
			return httpx.Invalid("id", "identifications are append-only; create a new one that supersedes it")
		},
		OnCreate: func(p *auth.Principal, in *Identification) {
			if in.OwnerUserID == "" {
				in.OwnerUserID = p.UserID
			}
			uid := p.UserID
			in.CreatedByUserID = &uid
			if in.VerificationState == "" {
				in.VerificationState = "AI_UNVERIFIED"
			}
			if len(in.Ranks) == 0 {
				in.Ranks = json.RawMessage(`{}`)
			}
			if len(in.Alternatives) == 0 {
				in.Alternatives = json.RawMessage(`[]`)
			}
		},
	}
)

// Handler serves analysis endpoints.
type Handler struct {
	DB postgres.Querier
}

// Routes mounts /encounters, /video-tracks, /identifications, /me/passport.
func (h *Handler) Routes(r chi.Router) {
	enc := &entity.Handlers[Encounter, *Encounter]{Store: EncounterStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"dive_id", "media_asset_id", "kind", "verification_state", "category"} {
				if v := r.URL.Query().Get(k); v != "" {
					q.Where1(k+" = ?", v)
				}
			}
			if r.URL.Query().Get("mine") == "true" {
				p := auth.FromContext(r.Context())
				if p == nil {
					return httpx.ErrUnauthorized
				}
				q.Where1("owner_user_id = ?", p.UserID)
			}
			if r.URL.Query().Get("in_passport") == "true" {
				q.Where = append(q.Where, "passport_added_at IS NOT NULL")
			}
			q.OrderBy = "start_s ASC NULLS LAST, id DESC"
			return nil
		}}
	r.Route("/encounters", func(r chi.Router) {
		enc.Mount(r)
		r.Get("/{id}/identifications", h.identificationsOf("ENCOUNTER"))
		r.Post("/{id}/passport", h.togglePassport(true))
		r.Delete("/{id}/passport", h.togglePassport(false))
	})

	tracks := &entity.Handlers[Track, *Track]{Store: TrackStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"media_asset_id", "encounter_id", "analysis_run_id"} {
				if v := r.URL.Query().Get(k); v != "" {
					q.Where1(k+" = ?", v)
				}
			}
			q.OrderBy = "start_s ASC NULLS LAST, id DESC"
			return nil
		}}
	r.Route("/video-tracks", func(r chi.Router) {
		tracks.Mount(r)
		r.Get("/{id}/identifications", h.identificationsOf("TRACK"))
	})

	idents := &entity.Handlers[Identification, *Identification]{Store: IdentificationStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"subject_type", "subject_id", "taxon_id", "verification_state"} {
				if v := r.URL.Query().Get(k); v != "" {
					q.Where1(k+" = ?", v)
				}
			}
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Identification, _ bool) {
			ev := "AI_GENERATED"
			if rec.Source != "AI" {
				ev = "EDITED"
			}
			provenance.UserEvent(r.Context(), h.DB, p, "taxonomic_identification", rec.ID, ev,
				map[string]any{"subject_type": rec.SubjectType, "subject_id": rec.SubjectID, "display_name": rec.DisplayName, "source": rec.Source})
		}}
	r.Route("/identifications", func(r chi.Router) {
		r.Get("/", idents.List)
		r.Post("/", idents.Create)
		r.Get("/{id}", idents.Get)
	})

	r.Get("/me/passport", h.passport)
}

// identificationsOf lists identifications of a subject the caller may read, newest first.
func (h *Handler) identificationsOf(subjectType string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		p := auth.FromContext(r.Context())
		id := chi.URLParam(r, "id")
		var err error
		switch subjectType {
		case "ENCOUNTER":
			_, err = EncounterStore.Get(r.Context(), h.DB, p, id)
		case "TRACK":
			_, err = TrackStore.Get(r.Context(), h.DB, p, id)
		}
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		items, err := postgres.Many[Identification](r.Context(), h.DB, `SELECT * FROM taxonomic_identifications
			WHERE subject_type = $1 AND subject_id = $2 AND deleted_at IS NULL ORDER BY created_at DESC, id DESC`, subjectType, id)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": items})
	}
}

func (h *Handler) togglePassport(add bool) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		p := auth.FromContext(r.Context())
		if p == nil {
			httpx.WriteError(w, r, httpx.ErrUnauthorized)
			return
		}
		e, err := EncounterStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		if !authz.IsOwner(p, e.Scope()) {
			httpx.WriteError(w, r, httpx.ErrForbidden)
			return
		}
		if add {
			now := time.Now().UTC()
			e.PassportAddedAt = &now
		} else {
			e.PassportAddedAt = nil
		}
		rec, _, err := EncounterStore.Apply(r.Context(), h.DB, p, e, e.Version, "")
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		httpx.WriteJSON(w, http.StatusOK, rec)
	}
}

// PassportEntry summarizes one taxon in a diver's Marine Life Passport.
type PassportEntry struct {
	DisplayName        string     `db:"display_name" json:"display_name"`
	TaxonID            *string    `db:"taxon_id" json:"taxon_id,omitempty"`
	DisplayRank        *string    `db:"display_rank" json:"display_rank,omitempty"`
	Encounters         int        `db:"encounters" json:"encounters"`
	Dives              int        `db:"dives" json:"dives"`
	FirstSeenAt        *time.Time `db:"first_seen_at" json:"first_seen_at,omitempty"`
	LastSeenAt         *time.Time `db:"last_seen_at" json:"last_seen_at,omitempty"`
	BestVerification   string     `db:"best_verification" json:"best_verification"`
	ReviewedEncounters int        `db:"reviewed_encounters" json:"reviewed_encounters"`
	SiteNames          []string   `db:"site_names" json:"site_names"`
	LatestEncounterID  string     `db:"latest_encounter_id" json:"latest_encounter_id"`
	ThumbnailKey       *string    `db:"thumbnail_key" json:"thumbnail_key,omitempty"`
}

// passport aggregates the caller's encounters by their latest identification.
func (h *Handler) passport(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	items, err := postgres.Many[PassportEntry](r.Context(), h.DB, `
		WITH latest AS (
			SELECT DISTINCT ON (subject_id) subject_id, taxon_id, display_name, display_rank, verification_state
			FROM taxonomic_identifications
			WHERE subject_type = 'ENCOUNTER' AND deleted_at IS NULL AND verification_state <> 'REJECTED'
			ORDER BY subject_id, created_at DESC, id DESC
		),
		rows AS (
			SELECT e.id AS encounter_id, e.dive_id, e.thumbnail_key, d.started_at, d.site_name,
			       l.taxon_id, l.display_name, l.display_rank, l.verification_state
			FROM encounters e
			JOIN dives d ON d.id = e.dive_id AND d.deleted_at IS NULL
			JOIN latest l ON l.subject_id = e.id
			WHERE e.owner_user_id = $1 AND e.deleted_at IS NULL AND e.kind = 'ANIMAL_SIGHTING'
		)
		SELECT display_name,
		       max(taxon_id) AS taxon_id,
		       max(display_rank) AS display_rank,
		       count(*)::int AS encounters,
		       count(DISTINCT dive_id)::int AS dives,
		       min(started_at) AS first_seen_at,
		       max(started_at) AS last_seen_at,
		       (ARRAY_AGG(verification_state ORDER BY CASE verification_state
		           WHEN 'EXPERT_VERIFIED' THEN 0 WHEN 'COMMUNITY_REVIEWED' THEN 1 WHEN 'USER_CONFIRMED' THEN 2 ELSE 3 END))[1] AS best_verification,
		       count(*) FILTER (WHERE verification_state IN ('USER_CONFIRMED','COMMUNITY_REVIEWED','EXPERT_VERIFIED'))::int AS reviewed_encounters,
		       COALESCE(ARRAY_AGG(DISTINCT site_name) FILTER (WHERE site_name IS NOT NULL), '{}') AS site_names,
		       (ARRAY_AGG(encounter_id ORDER BY started_at DESC))[1] AS latest_encounter_id,
		       (ARRAY_AGG(thumbnail_key ORDER BY started_at DESC) FILTER (WHERE thumbnail_key IS NOT NULL))[1] AS thumbnail_key
		FROM rows GROUP BY display_name ORDER BY last_seen_at DESC`, p.UserID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var stats struct {
		Dives      int `db:"dives" json:"dives"`
		Encounters int `db:"encounters" json:"encounters"`
	}
	_ = h.DB.QueryRow(r.Context(), `SELECT (SELECT count(*) FROM dives WHERE owner_user_id = $1 AND deleted_at IS NULL),
		(SELECT count(*) FROM encounters WHERE owner_user_id = $1 AND deleted_at IS NULL)`, p.UserID).Scan(&stats.Dives, &stats.Encounters)
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": items, "taxa": len(items), "dives": stats.Dives, "encounters": stats.Encounters})
}
