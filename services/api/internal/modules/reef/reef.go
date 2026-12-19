// Package reef manages persistent reef entities (COR-0027), their per-survey observations,
// ranked match proposals, append-only reviews and the longitudinal history view.
// Matches are never merged automatically; every decision is a reviewable user action.
package reef

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"regexp"
	"strings"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/analysis"
	"reefchronicle/services/api/internal/modules/projects"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/platform/ids"
	"reefchronicle/services/api/internal/platform/postgres"
)

var codeRe = regexp.MustCompile(`^[A-Z]{2,5}-[0-9]{3,6}$`)

// Entity is a Persistent Reef Entity.
type Entity struct {
	entity.Base
	OrgID                  string     `db:"org_id" json:"org_id"`
	ProjectID              string     `db:"project_id" json:"project_id"`
	PlotID                 *string    `db:"plot_id" json:"plot_id,omitempty"`
	Code                   string     `db:"code" json:"code"`
	Kind                   string     `db:"kind" json:"kind"`
	Name                   *string    `db:"name" json:"name,omitempty"`
	Description            string     `db:"description" json:"description"`
	TaxonID                *string    `db:"taxon_id" json:"taxon_id,omitempty"`
	DepthM                 *float64   `db:"depth_m" json:"depth_m,omitempty"`
	FirstObservedAt        *time.Time `db:"first_observed_at" json:"first_observed_at,omitempty"`
	ReferenceMediaAssetID  *string    `db:"reference_media_asset_id" json:"reference_media_asset_id,omitempty"`
	ReferenceObservationID *string    `db:"reference_observation_id" json:"reference_observation_id,omitempty"`
	ReferenceImageKey      *string    `db:"reference_image_key" json:"reference_image_key,omitempty"`
	Status                 string     `db:"status" json:"status"`
	MergedIntoEntityID     *string    `db:"merged_into_entity_id" json:"merged_into_entity_id,omitempty"`
	CreatedByUserID        *string    `db:"created_by_user_id" json:"created_by_user_id,omitempty"`
	OwnerUserID            string     `db:"owner_user_id" json:"owner_user_id"`
	Visibility             string     `db:"visibility" json:"visibility"`
}

// Scope implements entity.Record. Entities are sensitive reef locations.
func (e *Entity) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: e.OwnerUserID, OrgID: e.OrgID, Visibility: e.Visibility, Sensitive: true}
}

// Validate implements entity.Record.
func (e *Entity) Validate() error {
	var errs httpx.Errs
	errs.Require("project_id", e.ProjectID)
	if !codeRe.MatchString(e.Code) {
		errs.Add("code", "must look like COR-0027 (2–5 uppercase letters, dash, 3–6 digits)")
	}
	errs.OneOf("kind", e.Kind, []string{"CORAL_COLONY", "CORAL_PATCH", "RESTORATION_COLONY", "RESTORATION_STRUCTURE", "REEF_LANDMARK"}, false)
	errs.OneOf("status", e.Status, []string{"ACTIVE", "MERGED", "RETIRED"}, false)
	errs.OneOf("visibility", e.Visibility, authz.Visibilities, false)
	errs.Range("depth_m", e.DepthM, 0, 350)
	return errs.Err()
}

// Observation is one look at a reef feature during one survey/dive.
type Observation struct {
	entity.Base
	OwnerUserID       string          `db:"owner_user_id" json:"owner_user_id"`
	OrgID             *string         `db:"org_id" json:"org_id,omitempty"`
	SurveyID          *string         `db:"survey_id" json:"survey_id,omitempty"`
	ProjectID         *string         `db:"project_id" json:"project_id,omitempty"`
	PlotID            *string         `db:"plot_id" json:"plot_id,omitempty"`
	DiveID            *string         `db:"dive_id" json:"dive_id,omitempty"`
	MediaAssetID      *string         `db:"media_asset_id" json:"media_asset_id,omitempty"`
	EncounterID       *string         `db:"encounter_id" json:"encounter_id,omitempty"`
	VideoTrackID      *string         `db:"video_track_id" json:"video_track_id,omitempty"`
	EntityID          *string         `db:"entity_id" json:"entity_id,omitempty"`
	ObservedAt        time.Time       `db:"observed_at" json:"observed_at"`
	DepthM            *float64        `db:"depth_m" json:"depth_m,omitempty"`
	DepthSource       *string         `db:"depth_source" json:"depth_source,omitempty"`
	Condition         json.RawMessage `db:"condition" json:"condition"`
	CoverageNote      string          `db:"coverage_note" json:"coverage_note"`
	Notes             string          `db:"notes" json:"notes"`
	ThumbnailKey      *string         `db:"thumbnail_key" json:"thumbnail_key,omitempty"`
	VerificationState string          `db:"verification_state" json:"verification_state"`
	Visibility        string          `db:"visibility" json:"visibility"`
}

// Scope implements entity.Record.
func (o *Observation) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: o.OwnerUserID, Visibility: o.Visibility, Sensitive: true}
	if o.OrgID != nil {
		sc.OrgID = *o.OrgID
	}
	return sc
}

// ConditionFlags are the recordable condition observations. They describe what the
// observer saw, never a quantitative measurement.
var ConditionFlags = []string{"apparent_growth", "possible_bleaching", "fragmentation", "partial_mortality", "possible_loss", "restoration_activity"}

// Validate implements entity.Record.
func (o *Observation) Validate() error {
	var errs httpx.Errs
	if o.ObservedAt.IsZero() {
		errs.Add("observed_at", "is required")
	}
	errs.Range("depth_m", o.DepthM, 0, 350)
	errs.OneOf("verification_state", o.VerificationState, analysis.VerificationStates, false)
	errs.OneOf("visibility", o.Visibility, authz.Visibilities, false)
	if len(o.Condition) > 0 {
		var cond map[string]json.RawMessage
		if err := json.Unmarshal(o.Condition, &cond); err != nil {
			errs.Add("condition", "must be a JSON object")
		} else {
			for k := range cond {
				errs.OneOf("condition."+k, k, ConditionFlags, false)
			}
		}
	}
	return errs.Err()
}

// MatchProposal ranks one candidate entity for an observation.
type MatchProposal struct {
	entity.Base
	OwnerUserID       string          `db:"owner_user_id" json:"owner_user_id"`
	OrgID             *string         `db:"org_id" json:"org_id,omitempty"`
	ObservationID     string          `db:"observation_id" json:"observation_id"`
	CandidateEntityID string          `db:"candidate_entity_id" json:"candidate_entity_id"`
	Rank              int             `db:"rank" json:"rank"`
	OverallScore      float64         `db:"overall_score" json:"overall_score"`
	Components        json.RawMessage `db:"components" json:"components"`
	Method            string          `db:"method" json:"method"`
	Status            string          `db:"status" json:"status"`
	DecidedByUserID   *string         `db:"decided_by_user_id" json:"decided_by_user_id,omitempty"`
	DecidedAt         *time.Time      `db:"decided_at" json:"decided_at,omitempty"`
	ProvenanceEventID *string         `db:"provenance_event_id" json:"provenance_event_id,omitempty"`
	Visibility        string          `db:"visibility" json:"visibility"`
}

// Scope implements entity.Record.
func (m *MatchProposal) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: m.OwnerUserID, Visibility: m.Visibility, Sensitive: true}
	if m.OrgID != nil {
		sc.OrgID = *m.OrgID
	}
	return sc
}

// Validate implements entity.Record.
func (m *MatchProposal) Validate() error {
	var errs httpx.Errs
	errs.Require("observation_id", m.ObservationID)
	errs.Require("candidate_entity_id", m.CandidateEntityID)
	if m.OverallScore < 0 || m.OverallScore > 100 {
		errs.Add("overall_score", "must be between 0 and 100")
	}
	errs.OneOf("method", m.Method, []string{"APPEARANCE_ONLY", "LOCATION_ONLY", "COMBINED"}, false)
	errs.OneOf("status", m.Status, []string{"UNVERIFIED", "CONFIRMED", "REJECTED", "SUPERSEDED"}, false)
	errs.OneOf("visibility", m.Visibility, authz.Visibilities, false)
	if len(m.Components) > 0 && !json.Valid(m.Components) {
		errs.Add("components", "must be valid JSON")
	}
	return errs.Err()
}

// Review is an append-only verification decision.
type Review struct {
	ID             string    `db:"id" json:"id"`
	SubjectType    string    `db:"subject_type" json:"subject_type"`
	SubjectID      string    `db:"subject_id" json:"subject_id"`
	ReviewerUserID string    `db:"reviewer_user_id" json:"reviewer_user_id"`
	ReviewerRole   string    `db:"reviewer_role" json:"reviewer_role"`
	FromState      string    `db:"from_state" json:"from_state"`
	ToState        string    `db:"to_state" json:"to_state"`
	Rationale      string    `db:"rationale" json:"rationale"`
	CreatedAt      time.Time `db:"created_at" json:"created_at"`
}

// Stores.
var (
	EntityStore = &entity.Store[Entity, *Entity]{
		Table: "persistent_reef_entities", Type: "persistent_reef_entity", HasOrg: true,
		ProjectIDOf: func(e *Entity) string { return e.ProjectID },
		CanCreate: func(p *auth.Principal, in *Entity) error {
			if !authz.CanContributeScience(p, in.OrgID) {
				return httpx.ErrForbidden
			}
			return nil
		},
		CanUpdate: func(p *auth.Principal, existing, _ *Entity) error {
			if !authz.CanContributeScience(p, existing.OrgID) {
				return httpx.ErrForbidden
			}
			return nil
		},
		OnCreate: func(p *auth.Principal, in *Entity) {
			in.OwnerUserID = p.UserID
			uid := p.UserID
			in.CreatedByUserID = &uid
			if in.Status == "" {
				in.Status = "ACTIVE"
			}
			if in.Visibility == "" {
				in.Visibility = authz.ResearchOnly
			}
			in.Code = strings.ToUpper(strings.TrimSpace(in.Code))
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Entity) {
			in.OwnerUserID, in.OrgID, in.ProjectID, in.CreatedByUserID = existing.OwnerUserID, existing.OrgID, existing.ProjectID, existing.CreatedByUserID
			in.Code = strings.ToUpper(strings.TrimSpace(in.Code))
		},
	}
	ObservationStore = &entity.Store[Observation, *Observation]{
		Table: "observations", Type: "observation", HasOrg: true,
		ProjectIDOf: func(o *Observation) string {
			if o.ProjectID != nil {
				return *o.ProjectID
			}
			return ""
		},
		CanCreate: func(p *auth.Principal, in *Observation) error {
			if in.OwnerUserID != p.UserID && !p.IsAdmin() {
				return httpx.ErrForbidden
			}
			if in.OrgID != nil && *in.OrgID != "" && !authz.CanContributeScience(p, *in.OrgID) && p.RoleIn(*in.OrgID) != authz.RoleMember {
				// Non-members may still create observations attached to a project through a
				// contribution; the contributions module validates consent.
				return nil
			}
			return nil
		},
		CanUpdate: func(p *auth.Principal, existing, _ *Observation) error {
			if authz.IsOwner(p, existing.Scope()) || p.IsAdmin() {
				return nil
			}
			if existing.OrgID != nil && authz.CanReview(p, *existing.OrgID) {
				return nil
			}
			return httpx.ErrForbidden
		},
		OnCreate: func(p *auth.Principal, in *Observation) {
			if in.OwnerUserID == "" {
				in.OwnerUserID = p.UserID
			}
			if in.VerificationState == "" {
				in.VerificationState = "AI_UNVERIFIED"
			}
			if in.Visibility == "" {
				in.Visibility = authz.ResearchOnly
			}
			if len(in.Condition) == 0 {
				in.Condition = json.RawMessage(`{}`)
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Observation) {
			in.OwnerUserID = existing.OwnerUserID
			if len(in.Condition) == 0 {
				in.Condition = existing.Condition
			}
		},
	}
	MatchStore = &entity.Store[MatchProposal, *MatchProposal]{
		Table: "match_proposals", Type: "match_proposal", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *MatchProposal) error {
			if in.OwnerUserID != p.UserID && !p.IsAdmin() {
				return httpx.ErrForbidden
			}
			return nil
		},
		CanUpdate: func(p *auth.Principal, existing, _ *MatchProposal) error {
			if authz.IsOwner(p, existing.Scope()) || p.IsAdmin() {
				return nil
			}
			if existing.OrgID != nil && authz.CanReview(p, *existing.OrgID) {
				return nil
			}
			return httpx.ErrForbidden
		},
		OnCreate: func(p *auth.Principal, in *MatchProposal) {
			if in.OwnerUserID == "" {
				in.OwnerUserID = p.UserID
			}
			if in.Status == "" {
				in.Status = "UNVERIFIED"
			}
			if in.Method == "" {
				in.Method = "COMBINED"
			}
			if in.Visibility == "" {
				in.Visibility = authz.ResearchOnly
			}
			if len(in.Components) == 0 {
				in.Components = json.RawMessage(`{}`)
			}
			if in.Rank == 0 {
				in.Rank = 1
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *MatchProposal) {
			in.OwnerUserID, in.ObservationID, in.CandidateEntityID = existing.OwnerUserID, existing.ObservationID, existing.CandidateEntityID
			if len(in.Components) == 0 {
				in.Components = existing.Components
			}
		},
	}
)

// Handler serves the module.
type Handler struct {
	DB postgres.Querier
}

// Routes mounts /reef-entities, /observations, /match-proposals, /reviews.
func (h *Handler) Routes(r chi.Router) {
	entities := &entity.Handlers[Entity, *Entity]{Store: EntityStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"project_id", "plot_id", "kind", "status", "taxon_id"} {
				if v := r.URL.Query().Get(k); v != "" {
					q.Where1(k+" = ?", v)
				}
			}
			if v := r.URL.Query().Get("code"); v != "" {
				q.Where1("code = ?", strings.ToUpper(v))
			}
			q.OrderBy = "code ASC, id DESC"
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Entity, created bool) {
			ev := "EDITED"
			if created {
				ev = "CREATED"
			}
			provenance.UserEvent(r.Context(), h.DB, p, "persistent_reef_entity", rec.ID, ev, map[string]any{"code": rec.Code})
		}}
	r.Route("/reef-entities", func(r chi.Router) {
		r.Get("/", entities.List)
		r.Post("/", h.createEntity(entities))
		r.Get("/{id}", entities.Get)
		r.Put("/{id}", entities.Put)
		r.Patch("/{id}", entities.Patch)
		r.Delete("/{id}", entities.Delete)
		r.Get("/{id}/history", h.history)
		r.Get("/{id}/reviews", h.reviewsOf("persistent_reef_entity"))
	})

	observations := &entity.Handlers[Observation, *Observation]{Store: ObservationStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"survey_id", "project_id", "plot_id", "dive_id", "entity_id", "verification_state"} {
				if v := r.URL.Query().Get(k); v != "" {
					q.Where1(k+" = ?", v)
				}
			}
			if r.URL.Query().Get("unmatched") == "true" {
				q.Where = append(q.Where, "entity_id IS NULL")
			}
			q.OrderBy = "observed_at DESC, id DESC"
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Observation, created bool) {
			ev := "EDITED"
			if created {
				ev = "CREATED"
			}
			provenance.UserEvent(r.Context(), h.DB, p, "observation", rec.ID, ev, nil)
		}}
	r.Route("/observations", func(r chi.Router) {
		r.Get("/", observations.List)
		r.Post("/", h.createObservation(observations))
		r.Get("/{id}", observations.Get)
		r.Put("/{id}", observations.Put)
		r.Patch("/{id}", observations.Patch)
		r.Delete("/{id}", observations.Delete)
		r.Get("/{id}/match-proposals", h.proposalsOf)
		r.Get("/{id}/reviews", h.reviewsOf("observation"))
		r.Post("/{id}/reviews", h.review("observation"))
	})

	matches := &entity.Handlers[MatchProposal, *MatchProposal]{Store: MatchStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"observation_id", "candidate_entity_id", "status", "method"} {
				if v := r.URL.Query().Get(k); v != "" {
					q.Where1(k+" = ?", v)
				}
			}
			q.OrderBy = "observation_id, rank ASC, id DESC"
			return nil
		}}
	r.Route("/match-proposals", func(r chi.Router) {
		r.Get("/", matches.List)
		r.Post("/", h.createProposal(matches))
		r.Get("/{id}", matches.Get)
		r.Post("/{id}/decision", h.decide)
	})

	r.Post("/encounters/{id}/reviews", h.review("encounter"))
	r.Get("/encounters/{id}/reviews", h.reviewsOf("encounter"))
	r.Post("/identifications/{id}/reviews", h.review("taxonomic_identification"))
	r.Get("/identifications/{id}/reviews", h.reviewsOf("taxonomic_identification"))
}

// createEntity resolves org_id from the project before the generic create.
func (h *Handler) createEntity(next *entity.Handlers[Entity, *Entity]) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		body, err := httpx.ReadBody(r)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		var m map[string]any
		if err := json.Unmarshal(body, &m); err != nil {
			httpx.WriteError(w, r, httpx.Invalid("body", "malformed JSON"))
			return
		}
		pid, _ := m["project_id"].(string)
		if pid == "" {
			httpx.WriteError(w, r, httpx.Invalid("project_id", "is required"))
			return
		}
		org, err := projects.FillOrg(r.Context(), h.DB, pid)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		m["org_id"] = org
		if code, _ := m["code"].(string); strings.TrimSpace(code) == "" {
			next, err := NextCode(r.Context(), h.DB, pid, prefixFor(m["kind"]))
			if err != nil {
				httpx.WriteError(w, r, err)
				return
			}
			m["code"] = next
		}
		httpx.Replay(r, m)
		next.Create(w, r)
	}
}

func prefixFor(kind any) string {
	switch kind {
	case "RESTORATION_STRUCTURE":
		return "STR"
	case "REEF_LANDMARK":
		return "LMK"
	case "CORAL_PATCH":
		return "PAT"
	default:
		return "COR"
	}
}

// NextCode allocates the next readable code for a project and prefix (e.g. COR-0028).
func NextCode(ctx context.Context, q postgres.Querier, projectID, prefix string) (string, error) {
	var maxNum *int
	err := q.QueryRow(ctx, `SELECT max(substring(code from '[0-9]+$')::int) FROM persistent_reef_entities WHERE project_id = $1 AND code LIKE $2`, projectID, prefix+"-%").Scan(&maxNum)
	if err != nil {
		return "", err
	}
	n := 1
	if maxNum != nil {
		n = *maxNum + 1
	}
	return fmt.Sprintf("%s-%04d", prefix, n), nil
}

// createObservation fills org_id/project_id from the survey or plot when given.
func (h *Handler) createObservation(next *entity.Handlers[Observation, *Observation]) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		body, err := httpx.ReadBody(r)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		var m map[string]any
		if err := json.Unmarshal(body, &m); err != nil {
			httpx.WriteError(w, r, httpx.Invalid("body", "malformed JSON"))
			return
		}
		if pid, _ := m["project_id"].(string); pid != "" {
			org, err := projects.FillOrg(r.Context(), h.DB, pid)
			if err != nil {
				httpx.WriteError(w, r, err)
				return
			}
			m["org_id"] = org
		} else if plot, _ := m["plot_id"].(string); plot != "" {
			var org, proj string
			if err := h.DB.QueryRow(r.Context(), `SELECT org_id, project_id FROM monitoring_plots WHERE id = $1 AND deleted_at IS NULL`, plot).Scan(&org, &proj); err != nil {
				httpx.WriteError(w, r, httpx.Invalid("plot_id", "unknown plot"))
				return
			}
			m["org_id"], m["project_id"] = org, proj
		}
		httpx.Replay(r, m)
		next.Create(w, r)
	}
}

func (h *Handler) createProposal(next *entity.Handlers[MatchProposal, *MatchProposal]) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		body, err := httpx.ReadBody(r)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		var m map[string]any
		if err := json.Unmarshal(body, &m); err != nil {
			httpx.WriteError(w, r, httpx.Invalid("body", "malformed JSON"))
			return
		}
		if oid, _ := m["observation_id"].(string); oid != "" {
			obs, err := ObservationStore.Get(r.Context(), h.DB, auth.FromContext(r.Context()), oid)
			if err != nil {
				httpx.WriteError(w, r, httpx.Invalid("observation_id", "unknown or not visible"))
				return
			}
			if obs.OrgID != nil {
				m["org_id"] = *obs.OrgID
			}
		}
		httpx.Replay(r, m)
		next.Create(w, r)
	}
}

func (h *Handler) proposalsOf(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if _, err := ObservationStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id")); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	q := entity.Query{Page: httpx.Page{Limit: 50}, OrderBy: "rank ASC, id DESC"}
	q.Where1("observation_id = ?", chi.URLParam(r, "id"))
	list, err := MatchStore.List(r.Context(), h.DB, p, q)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, list)
}

type decision struct {
	// Decision is CONFIRM, REJECT or UNVERIFIED (leave open).
	Decision  string `json:"decision"`
	Rationale string `json:"rationale,omitempty"`
}

// decide records a human decision on a proposal. Confirming links the observation to the
// entity and marks sibling proposals SUPERSEDED. It never merges entities.
func (h *Handler) decide(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	mp, err := MatchStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.IsOwner(p, mp.Scope()) && !(mp.OrgID != nil && authz.CanReview(p, *mp.OrgID)) && !p.IsAdmin() {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	var in decision
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var errs httpx.Errs
	errs.OneOf("decision", in.Decision, []string{"CONFIRM", "REJECT", "UNVERIFIED"}, false)
	if err := errs.Err(); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	now := time.Now().UTC()
	from := mp.Status
	switch in.Decision {
	case "CONFIRM":
		mp.Status = "CONFIRMED"
	case "REJECT":
		mp.Status = "REJECTED"
	default:
		mp.Status = "UNVERIFIED"
	}
	mp.DecidedByUserID, mp.DecidedAt = &p.UserID, &now
	ev, err := provenance.Record(r.Context(), h.DB, provenance.Event{SubjectType: "match_proposal", SubjectID: mp.ID, EventType: "MATCH_DECIDED",
		ActorType: "USER", ActorID: &p.UserID, Details: mustJSON(map[string]any{"from": from, "to": mp.Status, "rationale": in.Rationale})})
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	mp.ProvenanceEventID = &ev.ID
	rec, _, err := MatchStore.Apply(r.Context(), h.DB, p, mp, mp.Version, "")
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if mp.Status == "CONFIRMED" {
		obs, err := postgres.Get[Observation](r.Context(), h.DB, "observations", mp.ObservationID)
		if err == nil {
			obs.EntityID = &mp.CandidateEntityID
			if obs.VerificationState == "AI_UNVERIFIED" {
				obs.VerificationState = "USER_CONFIRMED"
				if mp.OrgID != nil && authz.CanReview(p, *mp.OrgID) {
					obs.VerificationState = "EXPERT_VERIFIED"
				}
			}
			// Authorized above (owner or organization reviewer of the proposal).
			_, _, _ = ObservationStore.ApplyAuthorized(r.Context(), h.DB, p, &obs, obs.Version)
			_, _ = h.DB.Exec(r.Context(), `UPDATE match_proposals SET status = 'SUPERSEDED', updated_at = now(), version = version + 1
				WHERE observation_id = $1 AND id <> $2 AND status = 'UNVERIFIED' AND deleted_at IS NULL`, mp.ObservationID, mp.ID)
			_, _ = h.DB.Exec(r.Context(), `UPDATE persistent_reef_entities SET first_observed_at = LEAST(COALESCE(first_observed_at, $2), $2), updated_at = now()
				WHERE id = $1`, mp.CandidateEntityID, obs.ObservedAt)
		}
	}
	_, _ = insertReview(r.Context(), h.DB, Review{SubjectType: "match_proposal", SubjectID: mp.ID, ReviewerUserID: p.UserID,
		ReviewerRole: authz.ReviewerRole(p, deref(mp.OrgID)), FromState: from, ToState: mp.Status, Rationale: in.Rationale},
		mp.OwnerUserID, deref(mp.OrgID))
	httpx.WriteJSON(w, http.StatusOK, rec)
}

type reviewRequest struct {
	ToState   string `json:"to_state"`
	Rationale string `json:"rationale,omitempty"`
}

// review appends a verification transition on an observation, encounter or identification.
func (h *Handler) review(subjectType string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		p := auth.FromContext(r.Context())
		if p == nil {
			httpx.WriteError(w, r, httpx.ErrUnauthorized)
			return
		}
		var in reviewRequest
		if err := httpx.Decode(r, &in); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		var errs httpx.Errs
		errs.OneOf("to_state", in.ToState, analysis.VerificationStates, false)
		if err := errs.Err(); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		id := chi.URLParam(r, "id")
		var from, orgID string
		var owner string
		var apply func() error
		switch subjectType {
		case "observation":
			obs, err := ObservationStore.Get(r.Context(), h.DB, p, id)
			if err != nil {
				httpx.WriteError(w, r, err)
				return
			}
			from, owner, orgID = obs.VerificationState, obs.OwnerUserID, deref(obs.OrgID)
			apply = func() error {
				obs.VerificationState = in.ToState
				_, _, err := ObservationStore.ApplyAuthorized(r.Context(), h.DB, p, obs, obs.Version)
				return err
			}
		case "encounter":
			e, err := analysis.EncounterStore.Get(r.Context(), h.DB, p, id)
			if err != nil {
				httpx.WriteError(w, r, err)
				return
			}
			from, owner, orgID = e.VerificationState, e.OwnerUserID, deref(e.OrgID)
			apply = func() error {
				e.VerificationState = in.ToState
				_, _, err := analysis.EncounterStore.ApplyAuthorized(r.Context(), h.DB, p, e, e.Version)
				return err
			}
		case "taxonomic_identification":
			ident, err := analysis.IdentificationStore.Get(r.Context(), h.DB, p, id)
			if err != nil {
				httpx.WriteError(w, r, err)
				return
			}
			from, owner, orgID = ident.VerificationState, ident.OwnerUserID, deref(ident.OrgID)
			apply = func() error {
				var version int
				err := h.DB.QueryRow(r.Context(), `UPDATE taxonomic_identifications SET verification_state = $2, updated_at = now(), version = version + 1
					WHERE id = $1 RETURNING version`, id, in.ToState).Scan(&version)
				if err != nil {
					return err
				}
				// The owner's desktop learns about the new state through the change feed.
				ident.VerificationState, ident.Version = in.ToState, version
				sc := ident.Scope()
				return entity.RecordChange(r.Context(), h.DB, entity.Change{EntityType: "taxonomic_identification", EntityID: id,
					Version: version, Operation: "UPSERT", Payload: ident, ActorUserID: p.UserID, OwnerUserID: sc.OwnerUserID,
					OrgID: sc.OrgID, Visibility: sc.Visibility})
			}
		}
		if err := allowedTransition(p, owner, orgID, from, in.ToState); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		if err := apply(); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		rev, err := insertReview(r.Context(), h.DB, Review{SubjectType: subjectType, SubjectID: id, ReviewerUserID: p.UserID,
			ReviewerRole: authz.ReviewerRole(p, orgID), FromState: from, ToState: in.ToState, Rationale: in.Rationale}, owner, orgID)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		_, _ = provenance.Record(r.Context(), h.DB, provenance.Event{SubjectType: subjectType, SubjectID: id, EventType: "REVIEWED",
			ActorType: "USER", ActorID: &p.UserID, Details: mustJSON(map[string]any{"from": from, "to": in.ToState, "review_id": rev.ID})})
		httpx.WriteJSON(w, http.StatusCreated, rev)
	}
}

// allowedTransition encodes who may set which verification state.
//
//   - Owners may USER_CONFIRM or REJECT their own records.
//   - Reviewers/researchers/admins of the organization may set COMMUNITY_REVIEWED,
//     EXPERT_VERIFIED or REJECTED.
//   - Nobody can set AI_UNVERIFIED by hand except to reopen (admins).
func allowedTransition(p *auth.Principal, owner, orgID, from, to string) error {
	if from == to {
		return httpx.Invalid("to_state", "is already the current state")
	}
	isOwner := p.UserID == owner
	reviewer := orgID != "" && authz.CanReview(p, orgID)
	switch to {
	case "USER_CONFIRMED":
		if isOwner || reviewer || p.IsAdmin() {
			return nil
		}
	case "REJECTED":
		if isOwner || reviewer || p.IsAdmin() {
			return nil
		}
	case "COMMUNITY_REVIEWED", "EXPERT_VERIFIED":
		if reviewer || p.IsAdmin() {
			return nil
		}
	case "AI_UNVERIFIED":
		if p.IsAdmin() {
			return nil
		}
	}
	return httpx.ErrForbidden
}

// insertReview appends a review. Its change-feed entry is owned by the subject's owner so
// their desktop receives it, and is visible to the subject's organization reviewers.
func insertReview(ctx context.Context, q postgres.Querier, rv Review, subjectOwner, orgID string) (Review, error) {
	rv.ID = ids.New()
	rv.CreatedAt = time.Now().UTC()
	_, err := q.Exec(ctx, `INSERT INTO reviews (id, subject_type, subject_id, reviewer_user_id, reviewer_role, from_state, to_state, rationale, created_at)
		VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)`, rv.ID, rv.SubjectType, rv.SubjectID, rv.ReviewerUserID, rv.ReviewerRole, rv.FromState, rv.ToState, rv.Rationale, rv.CreatedAt)
	if err != nil {
		return rv, err
	}
	err = entity.RecordChange(ctx, q, entity.Change{EntityType: "review", EntityID: rv.ID, Version: 1, Operation: "UPSERT", Payload: rv,
		ActorUserID: rv.ReviewerUserID, OwnerUserID: cmp.Or(subjectOwner, rv.ReviewerUserID), OrgID: orgID, Visibility: authz.ResearchOnly})
	return rv, err
}

func (h *Handler) reviewsOf(subjectType string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		p := auth.FromContext(r.Context())
		id := chi.URLParam(r, "id")
		var err error
		switch subjectType {
		case "observation":
			_, err = ObservationStore.Get(r.Context(), h.DB, p, id)
		case "persistent_reef_entity":
			_, err = EntityStore.Get(r.Context(), h.DB, p, id)
		case "encounter":
			_, err = analysis.EncounterStore.Get(r.Context(), h.DB, p, id)
		case "taxonomic_identification":
			_, err = analysis.IdentificationStore.Get(r.Context(), h.DB, p, id)
		}
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		items, err := postgres.Many[Review](r.Context(), h.DB, `SELECT * FROM reviews WHERE subject_type = $1 AND subject_id = $2 ORDER BY created_at, id`, subjectType, id)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": items})
	}
}

// HistoryEntry is one dated observation of an entity with its identification and matches.
type HistoryEntry struct {
	Observation    Observation              `json:"observation"`
	Identification *analysis.Identification `json:"identification,omitempty"`
	Match          *MatchProposal           `json:"match,omitempty"`
	Reviews        []Review                 `json:"reviews"`
}

// history returns the longitudinal record of an entity: chronological observations with
// their current identification, the confirming match proposal and reviews. Coverage is
// reported separately from condition: a date without an observation is a gap, not a loss.
func (h *Handler) history(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	e, err := EntityStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	q := entity.Query{Page: httpx.Page{Limit: 200}, OrderBy: "observed_at ASC, id ASC"}
	q.Where1("entity_id = ?", e.ID)
	obsList, err := ObservationStore.List(r.Context(), h.DB, p, q)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	entries := make([]HistoryEntry, 0, len(obsList.Items))
	for _, obs := range obsList.Items {
		entry := HistoryEntry{Observation: *obs, Reviews: []Review{}}
		if ident, err := postgres.One[analysis.Identification](r.Context(), h.DB, `SELECT * FROM taxonomic_identifications
			WHERE subject_type = 'OBSERVATION' AND subject_id = $1 AND deleted_at IS NULL AND verification_state <> 'REJECTED'
			ORDER BY created_at DESC, id DESC LIMIT 1`, obs.ID); err == nil {
			entry.Identification = &ident
		}
		if m, err := postgres.One[MatchProposal](r.Context(), h.DB, `SELECT * FROM match_proposals WHERE observation_id = $1 AND candidate_entity_id = $2
			AND deleted_at IS NULL ORDER BY (status = 'CONFIRMED') DESC, rank ASC LIMIT 1`, obs.ID, e.ID); err == nil {
			entry.Match = &m
		}
		if revs, err := postgres.Many[Review](r.Context(), h.DB, `SELECT * FROM reviews WHERE subject_type = 'observation' AND subject_id = $1 ORDER BY created_at`, obs.ID); err == nil {
			entry.Reviews = revs
		}
		entries = append(entries, entry)
	}
	taxHistory, _ := postgres.Many[analysis.Identification](r.Context(), h.DB, `SELECT i.* FROM taxonomic_identifications i
		JOIN observations o ON o.id = i.subject_id AND i.subject_type = 'OBSERVATION'
		WHERE o.entity_id = $1 AND i.deleted_at IS NULL ORDER BY i.created_at`, e.ID)
	if taxHistory == nil {
		taxHistory = []analysis.Identification{}
	}
	entityReviews, _ := postgres.Many[Review](r.Context(), h.DB, `SELECT * FROM reviews WHERE subject_type = 'persistent_reef_entity' AND subject_id = $1 ORDER BY created_at`, e.ID)
	if entityReviews == nil {
		entityReviews = []Review{}
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{
		"entity":           e,
		"observations":     entries,
		"taxonomy_history": taxHistory,
		"entity_reviews":   entityReviews,
		"coverage": map[string]any{
			"observation_count": len(entries),
			"first_observed_at": firstTime(entries),
			"last_observed_at":  lastTime(entries),
			"note":              "Dates without observations are coverage gaps, not evidence of change or loss.",
		},
	})
}

func firstTime(entries []HistoryEntry) *time.Time {
	if len(entries) == 0 {
		return nil
	}
	t := entries[0].Observation.ObservedAt
	return &t
}

func lastTime(entries []HistoryEntry) *time.Time {
	if len(entries) == 0 {
		return nil
	}
	t := entries[len(entries)-1].Observation.ObservedAt
	return &t
}

func deref(s *string) string {
	if s == nil {
		return ""
	}
	return *s
}

func mustJSON(v any) json.RawMessage {
	raw, _ := json.Marshal(v)
	return raw
}

var _ = errors.Is
