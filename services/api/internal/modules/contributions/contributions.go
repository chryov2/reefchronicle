// Package contributions implements citizen-science contributions: offers when a dive may
// overlap a project's plots, explicit consent, organization review and honest impact metrics.
package contributions

import (
	"encoding/json"
	"net/http"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/dives"
	"reefchronicle/services/api/internal/modules/projects"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Contribution tracks one dive offered to one project.
type Contribution struct {
	entity.Base
	OwnerUserID    string          `db:"owner_user_id" json:"owner_user_id"`
	OrgID          string          `db:"org_id" json:"org_id"`
	DiveID         string          `db:"dive_id" json:"dive_id"`
	ProjectID      string          `db:"project_id" json:"project_id"`
	PlotID         *string         `db:"plot_id" json:"plot_id,omitempty"`
	Status         string          `db:"status" json:"status"`
	ConsentedAt    *time.Time      `db:"consented_at" json:"consented_at,omitempty"`
	ObservationIDs json.RawMessage `db:"observation_ids" json:"observation_ids"`
	ReviewNote     string          `db:"review_note" json:"review_note"`
	UsageNote      string          `db:"usage_note" json:"usage_note"`
	Visibility     string          `db:"visibility" json:"visibility"`
}

// Statuses in lifecycle order.
var Statuses = []string{"OFFERED", "ACCEPTED", "DECLINED", "UNDER_REVIEW", "REVIEWED", "USED"}

// Scope implements entity.Record.
func (c *Contribution) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: c.OwnerUserID, OrgID: c.OrgID, Visibility: c.Visibility}
}

// Validate implements entity.Record.
func (c *Contribution) Validate() error {
	var errs httpx.Errs
	errs.Require("dive_id", c.DiveID)
	errs.Require("project_id", c.ProjectID)
	errs.OneOf("status", c.Status, Statuses, false)
	errs.OneOf("visibility", c.Visibility, authz.Visibilities, false)
	if c.Status != "OFFERED" && c.Status != "DECLINED" && c.ConsentedAt == nil {
		errs.Add("consented_at", "contributions require explicit consent before they are accepted")
	}
	if len(c.ObservationIDs) > 0 && !json.Valid(c.ObservationIDs) {
		errs.Add("observation_ids", "must be valid JSON")
	}
	return errs.Err()
}

// Store persists contributions.
var Store = &entity.Store[Contribution, *Contribution]{
	Table: "contributions", Type: "contribution", HasOrg: true,
	ProjectIDOf: func(c *Contribution) string { return c.ProjectID },
	CanCreate: func(p *auth.Principal, in *Contribution) error {
		if in.OwnerUserID != p.UserID && !p.IsAdmin() {
			return httpx.ErrForbidden
		}
		return nil
	},
	CanUpdate: func(p *auth.Principal, existing, in *Contribution) error {
		if authz.IsOwner(p, existing.Scope()) || p.IsAdmin() || authz.CanReview(p, existing.OrgID) {
			return nil
		}
		return httpx.ErrForbidden
	},
	OnCreate: func(p *auth.Principal, in *Contribution) {
		if in.OwnerUserID == "" {
			in.OwnerUserID = p.UserID
		}
		if in.Status == "" {
			in.Status = "OFFERED"
		}
		if in.Visibility == "" {
			in.Visibility = authz.OrganizationOnly
		}
		if len(in.ObservationIDs) == 0 {
			in.ObservationIDs = json.RawMessage(`[]`)
		}
	},
	OnUpdate: func(p *auth.Principal, existing, in *Contribution) {
		in.OwnerUserID, in.OrgID, in.DiveID, in.ProjectID = existing.OwnerUserID, existing.OrgID, existing.DiveID, existing.ProjectID
		if len(in.ObservationIDs) == 0 {
			in.ObservationIDs = existing.ObservationIDs
		}
		// Only the diver can give consent; reviewers only move review states.
		if !authz.IsOwner(p, existing.Scope()) && !p.IsAdmin() {
			in.ConsentedAt = existing.ConsentedAt
			if in.Status == "ACCEPTED" && existing.Status != "ACCEPTED" {
				in.Status = existing.Status
			}
		}
	},
}

// Handler serves contribution endpoints.
type Handler struct {
	DB postgres.Querier
}

// Routes mounts /contributions, /dives/{id}/contribution-offers, /me/impact, /projects/{id}/impact.
func (h *Handler) Routes(r chi.Router) {
	hs := &entity.Handlers[Contribution, *Contribution]{Store: Store, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"dive_id", "project_id", "plot_id", "status"} {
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
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Contribution, created bool) {
			ev := "EDITED"
			if created {
				ev = "CREATED"
			}
			provenance.UserEvent(r.Context(), h.DB, p, "contribution", rec.ID, ev, map[string]any{"status": rec.Status})
		}}
	r.Route("/contributions", func(r chi.Router) {
		r.Get("/", hs.List)
		r.Post("/", h.create(hs))
		r.Get("/{id}", hs.Get)
		r.Patch("/{id}", hs.Patch)
		r.Post("/{id}/consent", h.consent)
	})
	r.Get("/dives/{id}/contribution-offers", h.offers)
	r.Get("/me/impact", h.myImpact)
	r.Get("/projects/{id}/impact", h.projectImpact)
}

func (h *Handler) create(next *entity.Handlers[Contribution, *Contribution]) http.HandlerFunc {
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
		var accepts bool
		_ = h.DB.QueryRow(r.Context(), `SELECT accepts_contributions FROM conservation_projects WHERE id = $1`, pid).Scan(&accepts)
		if !accepts {
			httpx.WriteError(w, r, httpx.Invalid("project_id", "this project does not accept contributions"))
			return
		}
		m["org_id"] = org
		httpx.Replay(r, m)
		next.Create(w, r)
	}
}

type consentRequest struct {
	Consent        bool     `json:"consent"`
	ObservationIDs []string `json:"observation_ids,omitempty"`
}

// consent records the diver's explicit decision for an offered contribution.
func (h *Handler) consent(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	c, err := Store.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.IsOwner(p, c.Scope()) {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	var in consentRequest
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	now := time.Now().UTC()
	if in.Consent {
		c.Status = "ACCEPTED"
		c.ConsentedAt = &now
		if in.ObservationIDs != nil {
			raw, _ := json.Marshal(in.ObservationIDs)
			c.ObservationIDs = raw
		}
	} else {
		c.Status = "DECLINED"
		c.ConsentedAt = nil
	}
	rec, _, err := Store.Apply(r.Context(), h.DB, p, c, c.Version, "")
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	provenance.UserEvent(r.Context(), h.DB, p, "contribution", rec.ID, "EDITED", map[string]any{"consent": in.Consent})
	httpx.WriteJSON(w, http.StatusOK, rec)
}

// Offer describes a project whose plots may overlap a dive.
type Offer struct {
	ProjectID   string  `db:"project_id" json:"project_id"`
	ProjectName string  `db:"project_name" json:"project_name"`
	OrgID       string  `db:"org_id" json:"org_id"`
	OrgName     string  `db:"org_name" json:"org_name"`
	PlotID      string  `db:"plot_id" json:"plot_id"`
	PlotCode    string  `db:"plot_code" json:"plot_code"`
	PlotName    string  `db:"plot_name" json:"plot_name"`
	DistanceM   float64 `db:"distance_m" json:"distance_m"`
	// Message is the user-facing prompt, e.g. "Your dive may contain observations from
	// Monitoring Plot P03. Would you like to contribute?"
	Message string `db:"-" json:"message"`
}

// offers finds projects accepting contributions with plots near the dive's surface position
// (within the plot radius + 500 m) or at the same dive site. Plot coordinates are never
// returned: only the distance class and the plot code.
func (h *Handler) offers(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	d, err := dives.DiveStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.IsOwner(p, d.Scope()) {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	// Use stored (ungeneralized) coordinates for the owner's own dive.
	var lat, lon *float64
	var siteID *string
	_ = h.DB.QueryRow(r.Context(), `SELECT surface_latitude, surface_longitude, site_id FROM dives WHERE id = $1`, d.ID).Scan(&lat, &lon, &siteID)
	items, err := postgres.Many[Offer](r.Context(), h.DB, `
		SELECT cp.id AS project_id, cp.name AS project_name, o.id AS org_id, o.name AS org_name,
		       mp.id AS plot_id, mp.code AS plot_code, mp.name AS plot_name,
		       COALESCE(CASE WHEN $1::float8 IS NOT NULL AND mp.geom IS NOT NULL
		            THEN ST_DistanceSphere(mp.geom, ST_SetSRID(ST_MakePoint($2::float8, $1::float8), 4326)) END, 0) AS distance_m
		FROM monitoring_plots mp
		JOIN conservation_projects cp ON cp.id = mp.project_id AND cp.deleted_at IS NULL AND cp.accepts_contributions AND cp.status = 'ACTIVE'
		JOIN organizations o ON o.id = cp.org_id AND o.deleted_at IS NULL
		WHERE mp.deleted_at IS NULL AND (
		    ($3::text IS NOT NULL AND mp.site_id = $3)
		    OR ($1::float8 IS NOT NULL AND mp.geom IS NOT NULL
		        AND ST_DWithin(mp.geom::geography, ST_SetSRID(ST_MakePoint($2::float8, $1::float8), 4326)::geography, COALESCE(mp.radius_m, 100) + 500))
		)
		ORDER BY distance_m ASC, mp.code ASC LIMIT 20`, lat, lon, siteID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	for i := range items {
		items[i].Message = "Your dive may contain observations from Monitoring Plot " + items[i].PlotCode + " (" + items[i].ProjectName + "). Would you like to contribute?"
		items[i].DistanceM = float64(int(items[i].DistanceM/100)) * 100 // coarse distance class only
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": items})
}

// Impact is the honest set of contribution metrics (counts of actual records).
type Impact struct {
	ContributedDives          int `db:"contributed_dives" json:"contributed_dives"`
	ContributedObservations   int `db:"contributed_observations" json:"contributed_observations"`
	PlotsDocumented           int `db:"plots_documented" json:"plots_documented"`
	RepeatObservations        int `db:"repeat_observations" json:"repeat_observations"`
	ReviewedObservations      int `db:"reviewed_observations" json:"reviewed_observations"`
	ObservationsUsedByPartner int `db:"observations_used" json:"observations_used_by_partners"`
	Contributors              int `db:"contributors" json:"contributors,omitempty"`
}

const impactSQL = `
WITH c AS (
    SELECT * FROM contributions WHERE deleted_at IS NULL AND status IN ('ACCEPTED','UNDER_REVIEW','REVIEWED','USED') AND %s
),
obs AS (
    SELECT o.* FROM observations o JOIN c ON c.dive_id = o.dive_id AND c.project_id = o.project_id WHERE o.deleted_at IS NULL
)
SELECT
    (SELECT count(DISTINCT dive_id) FROM c)::int AS contributed_dives,
    (SELECT count(*) FROM obs)::int AS contributed_observations,
    (SELECT count(DISTINCT plot_id) FROM obs WHERE plot_id IS NOT NULL)::int AS plots_documented,
    (SELECT count(*) FROM obs o WHERE o.entity_id IS NOT NULL AND EXISTS (
        SELECT 1 FROM observations prior WHERE prior.entity_id = o.entity_id AND prior.observed_at < o.observed_at AND prior.deleted_at IS NULL))::int AS repeat_observations,
    (SELECT count(*) FROM obs WHERE verification_state IN ('COMMUNITY_REVIEWED','EXPERT_VERIFIED'))::int AS reviewed_observations,
    (SELECT count(*) FROM obs o JOIN c ON c.dive_id = o.dive_id AND c.project_id = o.project_id WHERE c.status = 'USED')::int AS observations_used,
    (SELECT count(DISTINCT owner_user_id) FROM c)::int AS contributors`

func (h *Handler) myImpact(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	imp, err := postgres.One[Impact](r.Context(), h.DB, sprintf(impactSQL, "owner_user_id = $1"), p.UserID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	imp.Contributors = 0
	httpx.WriteJSON(w, http.StatusOK, imp)
}

func (h *Handler) projectImpact(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	proj, err := projects.ProjectStore.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	imp, err := postgres.One[Impact](r.Context(), h.DB, sprintf(impactSQL, "project_id = $1"), proj.ID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, imp)
}

func sprintf(format, where string) string {
	return replaceOnce(format, "%s", where)
}

func replaceOnce(s, old, repl string) string {
	for i := 0; i+len(old) <= len(s); i++ {
		if s[i:i+len(old)] == old {
			return s[:i] + repl + s[i+len(old):]
		}
	}
	return s
}
