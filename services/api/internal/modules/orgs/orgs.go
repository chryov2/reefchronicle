// Package orgs manages organizations (conservation organizations, research institutions,
// dive shops, operators) and their memberships.
package orgs

import (
	"context"
	"net/http"
	"regexp"
	"strings"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/platform/ids"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Kinds of organizations.
var Kinds = []string{"CONSERVATION_ORG", "RESEARCH_INSTITUTION", "DIVE_SHOP", "DIVE_OPERATOR"}

var slugRe = regexp.MustCompile(`^[a-z0-9]+(?:-[a-z0-9]+)*$`)

// Organization is an organizational account.
type Organization struct {
	entity.Base
	Slug        string  `db:"slug" json:"slug"`
	Name        string  `db:"name" json:"name"`
	Kind        string  `db:"kind" json:"kind"`
	Description string  `db:"description" json:"description"`
	WebsiteURL  *string `db:"website_url" json:"website_url,omitempty"`
	// DonationURL points at the organization's own donation system; the platform never
	// processes payments.
	DonationURL *string `db:"donation_url" json:"donation_url,omitempty"`
	LogoURL     *string `db:"logo_url" json:"logo_url,omitempty"`
	CountryCode *string `db:"country_code" json:"country_code,omitempty"`
	Visibility  string  `db:"visibility" json:"visibility"`
	OwnerUserID string  `db:"owner_user_id" json:"owner_user_id"`
}

// Scope implements entity.Record. The organization itself is org-scoped.
func (o *Organization) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: o.OwnerUserID, OrgID: o.ID, Visibility: o.Visibility}
}

// Validate implements entity.Record.
func (o *Organization) Validate() error {
	var errs httpx.Errs
	errs.Require("name", o.Name)
	if !slugRe.MatchString(o.Slug) {
		errs.Add("slug", "must be lowercase letters, digits and single hyphens")
	}
	errs.OneOf("kind", o.Kind, Kinds, false)
	errs.OneOf("visibility", o.Visibility, authz.Visibilities, false)
	for field, u := range map[string]*string{"website_url": o.WebsiteURL, "donation_url": o.DonationURL, "logo_url": o.LogoURL} {
		if u != nil && *u != "" && !strings.HasPrefix(*u, "https://") && !strings.HasPrefix(*u, "http://") {
			errs.Add(field, "must be an http(s) URL")
		}
	}
	return errs.Err()
}

// Membership links a user to an organization with a role.
type Membership struct {
	entity.Base
	OrgID           string  `db:"org_id" json:"org_id"`
	UserID          string  `db:"user_id" json:"user_id"`
	Role            string  `db:"role" json:"role"`
	Status          string  `db:"status" json:"status"`
	InvitedByUserID *string `db:"invited_by_user_id" json:"invited_by_user_id,omitempty"`
}

// Scope implements entity.Record: visible to the member and the organization.
func (m *Membership) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: m.UserID, OrgID: m.OrgID, Visibility: authz.OrganizationOnly}
}

// Validate implements entity.Record.
func (m *Membership) Validate() error {
	var errs httpx.Errs
	errs.Require("org_id", m.OrgID)
	errs.Require("user_id", m.UserID)
	errs.OneOf("role", m.Role, authz.Roles, false)
	errs.OneOf("status", m.Status, []string{"ACTIVE", "INVITED", "SUSPENDED"}, false)
	return errs.Err()
}

// Store persists organizations.
var Store = &entity.Store[Organization, *Organization]{
	Table: "organizations", Type: "organization", HasOrg: false,
	CanCreate: func(p *auth.Principal, _ *Organization) error { return nil },
	CanUpdate: func(p *auth.Principal, existing, _ *Organization) error {
		if !authz.CanManageOrg(p, existing.ID) && !authz.IsOwner(p, existing.Scope()) {
			return httpx.ErrForbidden
		}
		return nil
	},
	OnCreate: func(p *auth.Principal, in *Organization) {
		in.OwnerUserID = p.UserID
		if in.Visibility == "" {
			in.Visibility = authz.Public
		}
		in.Slug = strings.ToLower(strings.TrimSpace(in.Slug))
	},
	OnUpdate: func(_ *auth.Principal, existing, in *Organization) {
		in.OwnerUserID = existing.OwnerUserID
		in.Slug = strings.ToLower(strings.TrimSpace(in.Slug))
	},
}

// MemberStore persists memberships.
var MemberStore = &entity.Store[Membership, *Membership]{
	Table: "memberships", Type: "membership", HasOrg: true,
	CanCreate: func(p *auth.Principal, in *Membership) error {
		if !authz.CanManageOrg(p, in.OrgID) {
			return httpx.ErrForbidden
		}
		return nil
	},
	CanUpdate: func(p *auth.Principal, existing, in *Membership) error {
		if !authz.CanManageOrg(p, existing.OrgID) {
			return httpx.ErrForbidden
		}
		return nil
	},
	OnCreate: func(p *auth.Principal, in *Membership) {
		if in.Status == "" {
			in.Status = "ACTIVE"
		}
		inviter := p.UserID
		in.InvitedByUserID = &inviter
	},
	OnUpdate: func(_ *auth.Principal, existing, in *Membership) {
		in.OrgID, in.UserID, in.InvitedByUserID = existing.OrgID, existing.UserID, existing.InvitedByUserID
	},
}

// Handler serves organization endpoints.
type Handler struct {
	DB postgres.Querier
}

// Routes mounts /organizations and membership routes.
func (h *Handler) Routes(r chi.Router) {
	orgs := &entity.Handlers[Organization, *Organization]{Store: Store, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			if k := r.URL.Query().Get("kind"); k != "" {
				q.Where1("kind = ?", k)
			}
			if s := strings.TrimSpace(r.URL.Query().Get("q")); s != "" {
				q.Where1("name ILIKE ?", "%"+s+"%")
			}
			if r.URL.Query().Get("mine") == "true" {
				p := auth.FromContext(r.Context())
				if p == nil {
					return httpx.ErrUnauthorized
				}
				q.Where1("id IN (SELECT org_id FROM memberships WHERE user_id = ? AND status = 'ACTIVE' AND deleted_at IS NULL)", p.UserID)
			}
			q.OrderBy = "name ASC, id DESC"
			return nil
		},
		AfterWrite: func(r *http.Request, p *auth.Principal, rec *Organization, created bool) {
			if !created {
				provenance.UserEvent(r.Context(), h.DB, p, "organization", rec.ID, "EDITED", nil)
				return
			}
			// The creator administers the new organization.
			m := &Membership{OrgID: rec.ID, UserID: p.UserID, Role: authz.RoleOrgAdmin, Status: "ACTIVE"}
			m.ID = ids.New()
			m.Version = 1
			_ = postgres.Insert(r.Context(), h.DB, "memberships", m)
			_ = entity.RecordChange(r.Context(), h.DB, entity.Change{EntityType: "membership", EntityID: m.ID, Version: 1,
				Operation: "UPSERT", Payload: m, ActorUserID: p.UserID, OwnerUserID: p.UserID, OrgID: rec.ID, Visibility: authz.OrganizationOnly})
			provenance.UserEvent(r.Context(), h.DB, p, "organization", rec.ID, "CREATED", nil)
		},
	}
	r.Route("/organizations", func(r chi.Router) {
		orgs.Mount(r)
		r.Get("/by-slug/{slug}", h.bySlug)
		members := &entity.Handlers[Membership, *Membership]{Store: MemberStore, DB: h.DB,
			Filters: func(r *http.Request, q *entity.Query) error {
				q.Where1("org_id = ?", chi.URLParam(r, "org_id"))
				q.OrderBy = "role ASC, id DESC"
				return nil
			}}
		r.Route("/{org_id}/members", func(r chi.Router) {
			r.Get("/", members.List)
			r.Post("/", h.addMember(members))
			r.Get("/{id}", members.Get)
			r.Patch("/{id}", members.Patch)
			r.Delete("/{id}", h.removeMember)
		})
	})
}

func (h *Handler) bySlug(w http.ResponseWriter, r *http.Request) {
	o, err := postgres.One[Organization](r.Context(), h.DB, `SELECT * FROM organizations WHERE slug = $1 AND deleted_at IS NULL`, chi.URLParam(r, "slug"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.CanRead(auth.FromContext(r.Context()), o.Scope()) {
		httpx.WriteError(w, r, httpx.ErrNotFound)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, o)
}

// addMember forces org_id from the path before delegating to the generic create.
func (h *Handler) addMember(members *entity.Handlers[Membership, *Membership]) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		p := auth.FromContext(r.Context())
		if p == nil {
			httpx.WriteError(w, r, httpx.ErrUnauthorized)
			return
		}
		var in Membership
		if err := httpx.Decode(r, &in); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		in.OrgID = chi.URLParam(r, "org_id")
		ok, err := postgres.Exists(r.Context(), h.DB, "users", in.UserID)
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		if !ok {
			httpx.WriteError(w, r, httpx.Invalid("user_id", "unknown user"))
			return
		}
		rec, _, err := MemberStore.Apply(r.Context(), h.DB, p, &in, 0, "")
		if err != nil {
			httpx.WriteError(w, r, err)
			return
		}
		httpx.WriteJSON(w, http.StatusCreated, rec)
	}
}

// removeMember lets administrators remove anyone and members remove themselves.
func (h *Handler) removeMember(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	m, err := postgres.Get[Membership](r.Context(), h.DB, "memberships", chi.URLParam(r, "id"))
	if err != nil || m.OrgID != chi.URLParam(r, "org_id") {
		httpx.WriteError(w, r, httpx.ErrNotFound)
		return
	}
	if m.UserID != p.UserID && !authz.CanManageOrg(p, m.OrgID) {
		httpx.WriteError(w, r, httpx.ErrForbidden)
		return
	}
	if m.Role == authz.RoleOrgAdmin {
		var admins int
		_ = h.DB.QueryRow(r.Context(), `SELECT count(*) FROM memberships WHERE org_id = $1 AND role = 'ORG_ADMIN' AND status = 'ACTIVE' AND deleted_at IS NULL`, m.OrgID).Scan(&admins)
		if admins <= 1 {
			httpx.WriteError(w, r, httpx.Invalid("role", "an organization must keep at least one administrator"))
			return
		}
	}
	v, err := postgres.SoftDelete(r.Context(), h.DB, "memberships", m.ID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	_ = entity.RecordChange(r.Context(), h.DB, entity.Change{EntityType: "membership", EntityID: m.ID, Version: v, Operation: "DELETE",
		Payload: map[string]any{"id": m.ID, "deleted": true}, ActorUserID: p.UserID, OwnerUserID: m.UserID, OrgID: m.OrgID, Visibility: authz.OrganizationOnly})
	w.WriteHeader(http.StatusNoContent)
}

// OrgOfProject resolves a project's organization (used by other modules for authz).
func OrgOfProject(ctx context.Context, q postgres.Querier, projectID string) (string, error) {
	var org string
	err := q.QueryRow(ctx, `SELECT org_id FROM conservation_projects WHERE id = $1 AND deleted_at IS NULL`, projectID).Scan(&org)
	if err != nil {
		return "", httpx.Invalid("project_id", "unknown project")
	}
	return org, nil
}
