// Package users resolves authenticated principals, serves profiles and the personal
// species bucket list.
package users

import (
	"context"
	"errors"
	"net/http"
	"strings"
	"time"

	"github.com/go-chi/chi/v5"
	"github.com/jackc/pgx/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/platform/ids"
	"reefchronicle/services/api/internal/platform/postgres"
)

// User is a platform account, created on first authenticated request.
type User struct {
	entity.Base
	OIDCIssuer        string  `db:"oidc_issuer" json:"-"`
	OIDCSubject       string  `db:"oidc_subject" json:"-"`
	Email             *string `db:"email" json:"email,omitempty"`
	DisplayName       string  `db:"display_name" json:"display_name"`
	AvatarURL         *string `db:"avatar_url" json:"avatar_url,omitempty"`
	GlobalRole        string  `db:"global_role" json:"global_role"`
	ProfileVisibility string  `db:"profile_visibility" json:"profile_visibility"`
}

// Scope implements entity.Record.
func (u *User) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: u.ID, Visibility: u.ProfileVisibility}
}

// Validate implements entity.Record.
func (u *User) Validate() error {
	var errs httpx.Errs
	if len(u.DisplayName) > 120 {
		errs.Add("display_name", "must be at most 120 characters")
	}
	errs.OneOf("profile_visibility", u.ProfileVisibility, authz.Visibilities, false)
	errs.OneOf("global_role", u.GlobalRole, []string{"USER", "ADMIN"}, false)
	return errs.Err()
}

// MembershipView is a membership as seen on /me.
type MembershipView struct {
	OrgID   string `db:"org_id" json:"org_id"`
	OrgSlug string `db:"slug" json:"org_slug"`
	OrgName string `db:"name" json:"org_name"`
	Role    string `db:"role" json:"role"`
}

// Resolver turns token claims into a Principal, creating the user on first sight.
type Resolver struct {
	DB         postgres.Querier
	AdminEmail []string // emails granted ADMIN on creation (dev/bootstrap)
}

// Resolve upserts the user and loads active memberships.
func (r *Resolver) Resolve(ctx context.Context, c auth.Claims) (*auth.Principal, error) {
	issuer := strings.TrimSuffix(c.Issuer, "/")
	u, err := postgres.One[User](ctx, r.DB, `SELECT * FROM users WHERE oidc_issuer = $1 AND oidc_subject = $2 AND deleted_at IS NULL`, issuer, c.Subject)
	if errors.Is(err, postgres.ErrNotFound) {
		u = User{
			OIDCIssuer: issuer, OIDCSubject: c.Subject, DisplayName: c.Name, GlobalRole: "USER", ProfileVisibility: authz.Private,
		}
		if c.Email != "" {
			e := c.Email
			u.Email = &e
			for _, a := range r.AdminEmail {
				if strings.EqualFold(a, c.Email) {
					u.GlobalRole = "ADMIN"
				}
			}
		}
		if u.DisplayName == "" {
			u.DisplayName = c.Subject
		}
		u.ID = ids.New()
		u.Version = 1
		if err := postgres.Insert(ctx, r.DB, "users", &u); err != nil {
			if postgres.IsUniqueViolation(err) || errors.Is(err, postgres.ErrDuplicate) {
				// Concurrent first request: reload.
				u, err = postgres.One[User](ctx, r.DB, `SELECT * FROM users WHERE oidc_issuer = $1 AND oidc_subject = $2`, issuer, c.Subject)
				if err != nil {
					return nil, err
				}
			} else {
				return nil, err
			}
		}
	} else if err != nil {
		return nil, err
	} else if (c.Email != "" && (u.Email == nil || *u.Email != c.Email)) || (c.Name != "" && u.DisplayName == u.OIDCSubject) {
		// Keep identity claims fresh without bumping the user-visible version.
		email := u.Email
		if c.Email != "" {
			e := c.Email
			email = &e
		}
		name := u.DisplayName
		if c.Name != "" && u.DisplayName == u.OIDCSubject {
			name = c.Name
		}
		_, _ = r.DB.Exec(ctx, `UPDATE users SET email = $2, display_name = $3, updated_at = now() WHERE id = $1`, u.ID, email, name)
	}

	p := &auth.Principal{UserID: u.ID, Issuer: issuer, Subject: c.Subject, Name: u.DisplayName, GlobalRole: u.GlobalRole}
	if u.Email != nil {
		p.Email = *u.Email
	}
	rows, err := r.DB.Query(ctx, `SELECT org_id, role FROM memberships WHERE user_id = $1 AND status = 'ACTIVE' AND deleted_at IS NULL`, u.ID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	for rows.Next() {
		var m auth.Membership
		if err := rows.Scan(&m.OrgID, &m.Role); err != nil {
			return nil, err
		}
		p.Members = append(p.Members, m)
	}
	return p, rows.Err()
}

// BucketListItem is a species the diver hopes to see.
type BucketListItem struct {
	entity.Base
	OwnerUserID         string     `db:"owner_user_id" json:"owner_user_id"`
	OrgID               *string    `db:"org_id" json:"-"`
	TaxonID             *string    `db:"taxon_id" json:"taxon_id,omitempty"`
	Label               string     `db:"label" json:"label"`
	AddedAt             time.Time  `db:"added_at" json:"added_at"`
	AchievedEncounterID *string    `db:"achieved_encounter_id" json:"achieved_encounter_id,omitempty"`
	AchievedAt          *time.Time `db:"achieved_at" json:"achieved_at,omitempty"`
	Visibility          string     `db:"visibility" json:"visibility"`
}

// Scope implements entity.Record.
func (b *BucketListItem) Scope() authz.Scope {
	return authz.Scope{OwnerUserID: b.OwnerUserID, Visibility: b.Visibility}
}

// Validate implements entity.Record.
func (b *BucketListItem) Validate() error {
	var errs httpx.Errs
	errs.Require("label", b.Label)
	errs.OneOf("visibility", b.Visibility, authz.Visibilities, false)
	return errs.Err()
}

// BucketStore persists bucket list items.
var BucketStore = &entity.Store[BucketListItem, *BucketListItem]{
	Table: "bucket_list_items", Type: "bucket_list_item",
	CanCreate: func(p *auth.Principal, in *BucketListItem) error {
		if in.OwnerUserID != p.UserID && !p.IsAdmin() {
			return httpx.ErrForbidden
		}
		return nil
	},
	OnCreate: func(p *auth.Principal, in *BucketListItem) {
		if in.OwnerUserID == "" {
			in.OwnerUserID = p.UserID
		}
		if in.Visibility == "" {
			in.Visibility = authz.Private
		}
		if in.AddedAt.IsZero() {
			in.AddedAt = time.Now().UTC()
		}
	},
	OnUpdate: func(_ *auth.Principal, existing, in *BucketListItem) {
		in.OwnerUserID = existing.OwnerUserID
		if in.AddedAt.IsZero() {
			in.AddedAt = existing.AddedAt
		}
		if in.Visibility == "" {
			in.Visibility = existing.Visibility
		}
	},
}

// Handler serves user endpoints.
type Handler struct {
	DB postgres.Querier
}

// Routes mounts /me, /users/{id}, /me/bucket-list.
func (h *Handler) Routes(r chi.Router) {
	r.Get("/me", h.me)
	r.Patch("/me", h.patchMe)
	r.Get("/users/{id}", h.user)
	bl := &entity.Handlers[BucketListItem, *BucketListItem]{Store: BucketStore, DB: h.DB,
		Filters: func(r *http.Request, q *entity.Query) error {
			p := auth.FromContext(r.Context())
			if p == nil {
				return httpx.ErrUnauthorized
			}
			q.Where1("owner_user_id = ?", p.UserID)
			q.OrderBy = "added_at DESC, id DESC"
			return nil
		}}
	r.Route("/me/bucket-list", bl.Mount)
}

type meResponse struct {
	*User
	Memberships []MembershipView `json:"memberships"`
}

func (h *Handler) load(ctx context.Context, id string) (*User, []MembershipView, error) {
	u, err := postgres.Get[User](ctx, h.DB, "users", id)
	if err != nil {
		return nil, nil, err
	}
	ms, err := postgres.Many[MembershipView](ctx, h.DB, `SELECT m.org_id, o.slug, o.name, m.role FROM memberships m
		JOIN organizations o ON o.id = m.org_id WHERE m.user_id = $1 AND m.status = 'ACTIVE' AND m.deleted_at IS NULL AND o.deleted_at IS NULL ORDER BY o.name`, id)
	if err != nil {
		return nil, nil, err
	}
	return &u, ms, nil
}

func (h *Handler) me(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	u, ms, err := h.load(r.Context(), p.UserID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, meResponse{User: u, Memberships: ms})
}

type patchMe struct {
	DisplayName       *string `json:"display_name"`
	AvatarURL         *string `json:"avatar_url"`
	ProfileVisibility *string `json:"profile_visibility"`
	Version           int     `json:"version"`
}

func (h *Handler) patchMe(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var in patchMe
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	u, err := postgres.Get[User](r.Context(), h.DB, "users", p.UserID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if in.Version == 0 {
		in.Version = u.Version
	}
	if in.DisplayName != nil {
		u.DisplayName = strings.TrimSpace(*in.DisplayName)
	}
	if in.AvatarURL != nil {
		u.AvatarURL = in.AvatarURL
	}
	if in.ProfileVisibility != nil {
		u.ProfileVisibility = *in.ProfileVisibility
	}
	if err := u.Validate(); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if err := postgres.Update(r.Context(), h.DB, "users", &u, in.Version); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, u)
}

// PublicProfile is what other users may see.
type PublicProfile struct {
	ID          string  `json:"id"`
	DisplayName string  `json:"display_name"`
	AvatarURL   *string `json:"avatar_url,omitempty"`
}

func (h *Handler) user(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	u, err := postgres.Get[User](r.Context(), h.DB, "users", chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !authz.CanRead(p, u.Scope()) && !sharesOrganization(r.Context(), h.DB, p, u.ID) {
		httpx.WriteError(w, r, httpx.ErrNotFound)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, PublicProfile{ID: u.ID, DisplayName: u.DisplayName, AvatarURL: u.AvatarURL})
}

func sharesOrganization(ctx context.Context, q postgres.Querier, p *auth.Principal, other string) bool {
	if p == nil || len(p.Members) == 0 {
		return false
	}
	orgs := make([]string, 0, len(p.Members))
	for _, m := range p.Members {
		orgs = append(orgs, m.OrgID)
	}
	var ok bool
	err := q.QueryRow(ctx, `SELECT EXISTS (SELECT 1 FROM memberships WHERE user_id = $1 AND org_id = ANY($2) AND status = 'ACTIVE' AND deleted_at IS NULL)`, other, orgs).Scan(&ok)
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return false
	}
	return ok
}
