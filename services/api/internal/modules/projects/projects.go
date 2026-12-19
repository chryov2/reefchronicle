// Package projects implements the conservation hierarchy: conservation projects, dive sites,
// monitoring plots and surveys. Coordinates are generalized server-side per viewer.
package projects

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"regexp"
	"strconv"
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

var slugRe = regexp.MustCompile(`^[a-z0-9]+(?:-[a-z0-9]+)*$`)

// Project is a reef-monitoring programme run by an organization.
type Project struct {
	entity.Base
	OrgID                string     `db:"org_id" json:"org_id"`
	Slug                 string     `db:"slug" json:"slug"`
	Name                 string     `db:"name" json:"name"`
	Description          string     `db:"description" json:"description"`
	Status               string     `db:"status" json:"status"`
	StartedOn            *time.Time `db:"started_on" json:"started_on,omitempty"`
	EndedOn              *time.Time `db:"ended_on" json:"ended_on,omitempty"`
	Visibility           string     `db:"visibility" json:"visibility"`
	LocationVisibility   string     `db:"location_visibility" json:"location_visibility"`
	AcceptsContributions bool       `db:"accepts_contributions" json:"accepts_contributions"`
	OwnerUserID          string     `db:"owner_user_id" json:"owner_user_id"`
}

// Scope implements entity.Record.
func (p *Project) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: p.OwnerUserID, OrgID: p.OrgID, Visibility: p.Visibility}
}

// Validate implements entity.Record.
func (p *Project) Validate() error {
	var errs httpx.Errs
	errs.Require("org_id", p.OrgID)
	errs.Require("name", p.Name)
	if !slugRe.MatchString(p.Slug) {
		errs.Add("slug", "must be lowercase letters, digits and single hyphens")
	}
	errs.OneOf("status", p.Status, []string{"PLANNING", "ACTIVE", "PAUSED", "COMPLETED"}, false)
	errs.OneOf("visibility", p.Visibility, authz.Visibilities, false)
	errs.OneOf("location_visibility", p.LocationVisibility, authz.Visibilities, false)
	return errs.Err()
}

// Site is a dive site with an approximate surface position.
type Site struct {
	entity.Base
	OrgID              *string  `db:"org_id" json:"org_id,omitempty"`
	OwnerUserID        string   `db:"owner_user_id" json:"owner_user_id"`
	Name               string   `db:"name" json:"name"`
	CountryCode        *string  `db:"country_code" json:"country_code,omitempty"`
	Region             *string  `db:"region" json:"region,omitempty"`
	Latitude           *float64 `db:"latitude" json:"latitude,omitempty"`
	Longitude          *float64 `db:"longitude" json:"longitude,omitempty"`
	LocationPrecisionM *float64 `db:"location_precision_m" json:"location_precision_m,omitempty"`
	// Geom is maintained by a database trigger from the coordinates; never exposed.
	Geom        *string  `db:"geom" json:"-"`
	Description string   `db:"description" json:"description"`
	DepthMinM   *float64 `db:"depth_min_m" json:"depth_min_m,omitempty"`
	DepthMaxM   *float64 `db:"depth_max_m" json:"depth_max_m,omitempty"`
	Sensitive   bool     `db:"sensitive" json:"sensitive"`
	Visibility  string   `db:"visibility" json:"visibility"`
	// LocationPrecision tells the client how precise the returned coordinates are:
	// FULL, APPROXIMATE or NONE. Never stored.
	LocationPrecision string `db:"-" json:"location_precision,omitempty"`
}

// Scope implements entity.Record.
func (s *Site) Scope() authz.Scope {
	sc := authz.Scope{OwnerUserID: s.OwnerUserID, Visibility: s.Visibility, Sensitive: s.Sensitive}
	if s.OrgID != nil {
		sc.OrgID = *s.OrgID
	}
	return sc
}

// Validate implements entity.Record.
func (s *Site) Validate() error {
	var errs httpx.Errs
	errs.Require("name", s.Name)
	errs.Range("latitude", s.Latitude, -90, 90)
	errs.Range("longitude", s.Longitude, -180, 180)
	if (s.Latitude == nil) != (s.Longitude == nil) {
		errs.Add("longitude", "latitude and longitude must be given together")
	}
	errs.OneOf("visibility", s.Visibility, authz.Visibilities, false)
	return errs.Err()
}

// Plot is a monitoring plot inside a project at a site. Its position is always sensitive.
type Plot struct {
	entity.Base
	OrgID       string   `db:"org_id" json:"org_id"`
	ProjectID   string   `db:"project_id" json:"project_id"`
	SiteID      string   `db:"site_id" json:"site_id"`
	Code        string   `db:"code" json:"code"`
	Name        string   `db:"name" json:"name"`
	Description string   `db:"description" json:"description"`
	DepthMinM   *float64 `db:"depth_min_m" json:"depth_min_m,omitempty"`
	DepthMaxM   *float64 `db:"depth_max_m" json:"depth_max_m,omitempty"`
	Latitude    *float64 `db:"latitude" json:"latitude,omitempty"`
	Longitude   *float64 `db:"longitude" json:"longitude,omitempty"`
	RadiusM     *float64 `db:"radius_m" json:"radius_m,omitempty"`
	// Geom is maintained by a database trigger from the coordinates; never exposed.
	Geom              *string         `db:"geom" json:"-"`
	Landmarks         json.RawMessage `db:"landmarks" json:"landmarks"`
	Visibility        string          `db:"visibility" json:"visibility"`
	OwnerUserID       string          `db:"owner_user_id" json:"owner_user_id"`
	LocationPrecision string          `db:"-" json:"location_precision,omitempty"`
}

// Scope implements entity.Record. Plots are always sensitive locations.
func (p *Plot) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: p.OwnerUserID, OrgID: p.OrgID, Visibility: p.Visibility, Sensitive: true}
}

// Validate implements entity.Record.
func (p *Plot) Validate() error {
	var errs httpx.Errs
	errs.Require("project_id", p.ProjectID)
	errs.Require("site_id", p.SiteID)
	errs.Require("code", p.Code)
	errs.Require("name", p.Name)
	errs.Range("latitude", p.Latitude, -90, 90)
	errs.Range("longitude", p.Longitude, -180, 180)
	errs.OneOf("visibility", p.Visibility, authz.Visibilities, false)
	if len(p.Landmarks) > 0 && !json.Valid(p.Landmarks) {
		errs.Add("landmarks", "must be valid JSON")
	}
	return errs.Err()
}

// Survey is one monitoring visit to a plot.
type Survey struct {
	entity.Base
	OrgID          string    `db:"org_id" json:"org_id"`
	ProjectID      string    `db:"project_id" json:"project_id"`
	PlotID         string    `db:"plot_id" json:"plot_id"`
	DiveID         *string   `db:"dive_id" json:"dive_id,omitempty"`
	SurveyedAt     time.Time `db:"surveyed_at" json:"surveyed_at"`
	SurveyorUserID string    `db:"surveyor_user_id" json:"surveyor_user_id"`
	Method         string    `db:"method" json:"method"`
	Notes          string    `db:"notes" json:"notes"`
	Status         string    `db:"status" json:"status"`
	Visibility     string    `db:"visibility" json:"visibility"`
	OwnerUserID    string    `db:"owner_user_id" json:"owner_user_id"`
}

// Scope implements entity.Record.
func (s *Survey) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: s.OwnerUserID, OrgID: s.OrgID, Visibility: s.Visibility}
}

// Validate implements entity.Record.
func (s *Survey) Validate() error {
	var errs httpx.Errs
	errs.Require("project_id", s.ProjectID)
	errs.Require("plot_id", s.PlotID)
	if s.SurveyedAt.IsZero() {
		errs.Add("surveyed_at", "is required")
	}
	errs.OneOf("method", s.Method, []string{"VIDEO_TRANSECT", "ROVING", "FIXED_POINT", "OTHER"}, false)
	errs.OneOf("status", s.Status, []string{"DRAFT", "SUBMITTED", "REVIEWED"}, false)
	errs.OneOf("visibility", s.Visibility, authz.Visibilities, false)
	return errs.Err()
}

func precisionLabel(p authz.Precision) string {
	switch p {
	case authz.PrecisionFull:
		return "FULL"
	case authz.PrecisionApproximate:
		return "APPROXIMATE"
	default:
		return "NONE"
	}
}

// Stores for the module (exported so sync and seed can reuse the same rules).
var (
	ProjectStore = &entity.Store[Project, *Project]{
		Table: "conservation_projects", Type: "conservation_project", HasOrg: true,
		ProjectIDOf: func(p *Project) string { return p.ID },
		CanCreate: func(p *auth.Principal, in *Project) error {
			if !authz.CanManageOrg(p, in.OrgID) {
				return httpx.ErrForbidden
			}
			return nil
		},
		CanUpdate: func(p *auth.Principal, existing, _ *Project) error {
			if !authz.CanManageOrg(p, existing.OrgID) {
				return httpx.ErrForbidden
			}
			return nil
		},
		OnCreate: func(p *auth.Principal, in *Project) {
			in.OwnerUserID = p.UserID
			in.Slug = strings.ToLower(strings.TrimSpace(in.Slug))
			if in.Status == "" {
				in.Status = "ACTIVE"
			}
			if in.Visibility == "" {
				in.Visibility = authz.OrganizationOnly
			}
			if in.LocationVisibility == "" {
				in.LocationVisibility = authz.PublicApproximate
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Project) {
			in.OwnerUserID, in.OrgID = existing.OwnerUserID, existing.OrgID
			in.Slug = strings.ToLower(strings.TrimSpace(in.Slug))
		},
	}

	SiteStore = &entity.Store[Site, *Site]{
		Table: "dive_sites", Type: "dive_site", HasOrg: true,
		CanCreate: func(p *auth.Principal, in *Site) error {
			if in.OrgID != nil && *in.OrgID != "" && !authz.CanContributeScience(p, *in.OrgID) {
				return httpx.ErrForbidden
			}
			return nil
		},
		OnCreate: func(p *auth.Principal, in *Site) {
			in.OwnerUserID = p.UserID
			if in.Visibility == "" {
				in.Visibility = authz.PublicApproximate
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Site) {
			in.OwnerUserID = existing.OwnerUserID
			in.OrgID = existing.OrgID
		},
		Redact: func(p *auth.Principal, s *Site) {
			prec := authz.LocationPrecision(p, s.Scope())
			s.Latitude, s.Longitude = authz.Generalize(s.Latitude, s.Longitude, prec)
			if prec != authz.PrecisionFull {
				s.LocationPrecisionM = nil
			}
			s.LocationPrecision = precisionLabel(prec)
		},
	}

	PlotStore = &entity.Store[Plot, *Plot]{
		Table: "monitoring_plots", Type: "monitoring_plot", HasOrg: true,
		ProjectIDOf: func(p *Plot) string { return p.ProjectID },
		CanCreate: func(p *auth.Principal, in *Plot) error {
			if !authz.CanManageOrg(p, in.OrgID) && p.RoleIn(in.OrgID) != authz.RoleResearcher {
				return httpx.ErrForbidden
			}
			return nil
		},
		CanUpdate: func(p *auth.Principal, existing, _ *Plot) error {
			if !authz.CanManageOrg(p, existing.OrgID) && p.RoleIn(existing.OrgID) != authz.RoleResearcher {
				return httpx.ErrForbidden
			}
			return nil
		},
		OnCreate: func(p *auth.Principal, in *Plot) {
			in.OwnerUserID = p.UserID
			if in.Visibility == "" {
				in.Visibility = authz.ResearchOnly
			}
			if len(in.Landmarks) == 0 {
				in.Landmarks = json.RawMessage(`[]`)
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Plot) {
			in.OwnerUserID, in.OrgID, in.ProjectID = existing.OwnerUserID, existing.OrgID, existing.ProjectID
			if len(in.Landmarks) == 0 {
				in.Landmarks = existing.Landmarks
			}
		},
		Redact: func(p *auth.Principal, pl *Plot) {
			prec := authz.LocationPrecision(p, pl.Scope())
			pl.Latitude, pl.Longitude = authz.Generalize(pl.Latitude, pl.Longitude, prec)
			if prec != authz.PrecisionFull {
				pl.RadiusM = nil
				pl.Landmarks = json.RawMessage(`[]`)
			}
			pl.LocationPrecision = precisionLabel(prec)
		},
	}

	SurveyStore = &entity.Store[Survey, *Survey]{
		Table: "surveys", Type: "survey", HasOrg: true,
		ProjectIDOf: func(s *Survey) string { return s.ProjectID },
		CanCreate: func(p *auth.Principal, in *Survey) error {
			if !authz.CanContributeScience(p, in.OrgID) {
				return httpx.ErrForbidden
			}
			return nil
		},
		CanUpdate: func(p *auth.Principal, existing, in *Survey) error {
			if authz.IsOwner(p, existing.Scope()) || authz.CanReview(p, existing.OrgID) {
				return nil
			}
			return httpx.ErrForbidden
		},
		OnCreate: func(p *auth.Principal, in *Survey) {
			in.OwnerUserID = p.UserID
			if in.SurveyorUserID == "" {
				in.SurveyorUserID = p.UserID
			}
			if in.Method == "" {
				in.Method = "VIDEO_TRANSECT"
			}
			if in.Status == "" {
				in.Status = "DRAFT"
			}
			if in.Visibility == "" {
				in.Visibility = authz.ResearchOnly
			}
		},
		OnUpdate: func(_ *auth.Principal, existing, in *Survey) {
			in.OwnerUserID, in.OrgID, in.ProjectID = existing.OwnerUserID, existing.OrgID, existing.ProjectID
		},
	}
)

// FillOrg resolves org_id from project_id for project-scoped records.
func FillOrg(ctx context.Context, q postgres.Querier, projectID string) (string, error) {
	var org string
	if err := q.QueryRow(ctx, `SELECT org_id FROM conservation_projects WHERE id = $1 AND deleted_at IS NULL`, projectID).Scan(&org); err != nil {
		return "", httpx.Invalid("project_id", "unknown project")
	}
	return org, nil
}

// Handler serves the module routes.
type Handler struct {
	DB postgres.Querier
}

// Routes mounts /projects, /sites, /plots, /surveys.
func (h *Handler) Routes(r chi.Router) {
	projects := &entity.Handlers[Project, *Project]{Store: ProjectStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			if v := r.URL.Query().Get("org_id"); v != "" {
				q.Where1("org_id = ?", v)
			}
			if v := r.URL.Query().Get("status"); v != "" {
				q.Where1("status = ?", v)
			}
			if r.URL.Query().Get("accepts_contributions") == "true" {
				q.Where = append(q.Where, "accepts_contributions")
			}
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Project, created bool) {
			provenance.UserEvent(r.Context(), h.DB, p, "conservation_project", rec.ID, eventOf(created), nil)
		}}
	r.Route("/projects", func(r chi.Router) {
		projects.Mount(r)
		r.Get("/{id}/plots", h.plotsOfProject)
	})

	sites := &entity.Handlers[Site, *Site]{Store: SiteStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			if v := r.URL.Query().Get("org_id"); v != "" {
				q.Where1("org_id = ?", v)
			}
			if v := r.URL.Query().Get("country_code"); v != "" {
				q.Where1("country_code = ?", strings.ToUpper(v))
			}
			if s := strings.TrimSpace(r.URL.Query().Get("q")); s != "" {
				q.Where1("name ILIKE ?", "%"+s+"%")
			}
			return h.bboxFilter(r, q)
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Site, created bool) {
			provenance.UserEvent(r.Context(), h.DB, p, "dive_site", rec.ID, eventOf(created), nil)
		}}
	r.Route("/sites", sites.Mount)

	plots := &entity.Handlers[Plot, *Plot]{Store: PlotStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			if v := r.URL.Query().Get("project_id"); v != "" {
				q.Where1("project_id = ?", v)
			}
			if v := r.URL.Query().Get("site_id"); v != "" {
				q.Where1("site_id = ?", v)
			}
			q.OrderBy = "code ASC, id DESC"
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Plot, created bool) {
			provenance.UserEvent(r.Context(), h.DB, p, "monitoring_plot", rec.ID, eventOf(created), nil)
		}}
	r.Route("/plots", func(r chi.Router) {
		r.Get("/", plots.List)
		r.Post("/", h.withOrg(plots.Create, projectIDOf))
		r.Get("/{id}", plots.Get)
		r.Put("/{id}", plots.Put)
		r.Patch("/{id}", plots.Patch)
		r.Delete("/{id}", plots.Delete)
	})

	surveys := &entity.Handlers[Survey, *Survey]{Store: SurveyStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			for _, k := range []string{"project_id", "plot_id", "dive_id", "status"} {
				if v := r.URL.Query().Get(k); v != "" {
					q.Where1(k+" = ?", v)
				}
			}
			q.OrderBy = "surveyed_at DESC, id DESC"
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Survey, created bool) {
			provenance.UserEvent(r.Context(), h.DB, p, "survey", rec.ID, eventOf(created), nil)
		}}
	r.Route("/surveys", func(r chi.Router) {
		r.Get("/", surveys.List)
		r.Post("/", h.withOrg(surveys.Create, projectIDOf))
		r.Get("/{id}", surveys.Get)
		r.Put("/{id}", surveys.Put)
		r.Patch("/{id}", surveys.Patch)
		r.Delete("/{id}", surveys.Delete)
	})
}

func eventOf(created bool) string {
	if created {
		return "CREATED"
	}
	return "EDITED"
}

func (h *Handler) plotsOfProject(w http.ResponseWriter, r *http.Request) {
	page, err := httpx.ParsePage(r)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	q := entity.Query{Page: page, OrderBy: "code ASC, id DESC"}
	q.Where1("project_id = ?", chi.URLParam(r, "id"))
	list, err := PlotStore.List(r.Context(), h.DB, auth.FromContext(r.Context()), q)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, list)
}

// bboxFilter restricts sites to a bounding box (min_lon,min_lat,max_lon,max_lat). It uses the
// PostGIS geometry column; results are still generalized per viewer afterwards.
func (h *Handler) bboxFilter(r *http.Request, q *entity.Query) error {
	bbox := r.URL.Query().Get("bbox")
	if bbox == "" {
		return nil
	}
	parts := strings.Split(bbox, ",")
	if len(parts) != 4 {
		return httpx.Invalid("bbox", "must be min_lon,min_lat,max_lon,max_lat")
	}
	var vals [4]float64
	for i, s := range parts {
		v, err := strconv.ParseFloat(strings.TrimSpace(s), 64)
		if err != nil {
			return httpx.Invalid("bbox", "must contain numbers")
		}
		vals[i] = v
	}
	q.Args = append(q.Args, vals[0], vals[1], vals[2], vals[3])
	n := len(q.Args)
	q.Where = append(q.Where, fmt.Sprintf("geom IS NOT NULL AND geom && ST_MakeEnvelope($%d, $%d, $%d, $%d, 4326)", n-3, n-2, n-1, n))
	return nil
}

// withOrg reads the request body once, resolves org_id from project_id and replays the body
// (with org_id injected) to the generic create handler.
func (h *Handler) withOrg(next http.HandlerFunc, projectOf func([]byte) string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		body, err := httpx.ReadBody(r)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		pid := projectOf(body)
		if pid == "" {
			httpx.WriteError(w, r, httpx.Invalid("project_id", "is required"))
			return
		}
		org, err := FillOrg(r.Context(), h.DB, pid)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		var m map[string]any
		if err := json.Unmarshal(body, &m); err != nil {
			httpx.WriteError(w, r, httpx.Invalid("body", "malformed JSON"))
			return
		}
		m["org_id"] = org
		httpx.Replay(r, m)
		next(w, r)
	}
}

func projectIDOf(body []byte) string {
	var m struct {
		ProjectID string `json:"project_id"`
	}
	_ = json.Unmarshal(body, &m)
	return m.ProjectID
}
