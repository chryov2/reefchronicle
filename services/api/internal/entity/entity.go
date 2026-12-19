// Package entity implements the shared persistence pattern for versioned domain records:
// optimistic concurrency, soft delete, server-side authorization on every path, visibility
// pre-filtering in SQL and an append-only change log that feeds synchronization.
package entity

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/platform/ids"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Base holds the identity and audit columns every entity embeds.
type Base struct {
	ID string `db:"id" json:"id"`
	postgres.Audit
}

// GetID implements Record.
func (b *Base) GetID() string { return b.ID }

// SetID implements Record.
func (b *Base) SetID(id string) { b.ID = id }

// GetVersion implements Record.
func (b *Base) GetVersion() int { return b.Version }

// Record is implemented (with pointer receivers) by every entity type.
type Record interface {
	GetID() string
	SetID(string)
	GetVersion() int
	// Scope returns the access attributes used by authz.
	Scope() authz.Scope
	// Validate checks field constraints.
	Validate() error
}

// Change is one accepted mutation, appended to sync_changes.
type Change struct {
	ChangeID    string
	EntityType  string
	EntityID    string
	Version     int
	Operation   string // UPSERT | DELETE
	Payload     any
	ActorUserID string
	OwnerUserID string
	OrgID       string
	ProjectID   string
	Visibility  string
}

// RecordChange appends a change. Duplicate change ids are ignored (idempotency).
func RecordChange(ctx context.Context, q postgres.Querier, c Change) error {
	if c.ChangeID == "" {
		c.ChangeID = ids.New()
	}
	payload, err := json.Marshal(c.Payload)
	if err != nil {
		return err
	}
	_, err = q.Exec(ctx, `INSERT INTO sync_changes
		(change_id, entity_type, entity_id, version, operation, payload, actor_user_id, owner_user_id, org_id, project_id, visibility)
		VALUES ($1, $2, $3, $4, $5, $6, NULLIF($7, ''), NULLIF($8, ''), NULLIF($9, ''), NULLIF($10, ''), $11)
		ON CONFLICT (change_id) DO NOTHING`,
		c.ChangeID, c.EntityType, c.EntityID, c.Version, c.Operation, payload,
		c.ActorUserID, c.OwnerUserID, c.OrgID, c.ProjectID, c.Visibility)
	return err
}

// ChangeExists reports whether change_id was already applied, returning its stored version.
func ChangeExists(ctx context.Context, q postgres.Querier, changeID string) (int, bool, error) {
	var v int
	err := q.QueryRow(ctx, `SELECT version FROM sync_changes WHERE change_id = $1`, changeID).Scan(&v)
	if errors.Is(err, pgx.ErrNoRows) {
		return 0, false, nil
	}
	if err != nil {
		return 0, false, err
	}
	return v, true, nil
}

// Store is the typed persistence facade for one table.
type Store[T any, PT interface {
	*T
	Record
}] struct {
	Table string
	// Type is the entity_type label used in the change log and sync payloads.
	Type string
	// HasOrg is true when the table has an org_id column (enables org-based visibility).
	HasOrg bool
	// ProjectIDOf optionally returns the project id for change-log scoping.
	ProjectIDOf func(PT) string
	// CanCreate authorizes a create. Required.
	CanCreate func(p *auth.Principal, in PT) error
	// CanUpdate authorizes an update of existing with in. Defaults to authz.CanWrite(existing).
	CanUpdate func(p *auth.Principal, existing, in PT) error
	// OnCreate normalizes a new record (set owner, defaults). Optional.
	OnCreate func(p *auth.Principal, in PT)
	// OnUpdate copies immutable fields from existing onto in. Optional.
	OnUpdate func(p *auth.Principal, existing, in PT)
	// Redact adjusts a record before it is returned to the viewer (location precision).
	Redact func(p *auth.Principal, rec PT)
}

// Get loads a visible record or returns ErrNotFound (never 403, to avoid existence leaks).
func (s *Store[T, PT]) Get(ctx context.Context, q postgres.Querier, p *auth.Principal, id string) (*T, error) {
	rec, err := postgres.Get[T](ctx, q, s.Table, id)
	if err != nil {
		return nil, err
	}
	pt := PT(&rec)
	if !authz.CanRead(p, pt.Scope()) {
		return nil, httpx.ErrNotFound
	}
	if s.Redact != nil {
		s.Redact(p, pt)
	}
	return &rec, nil
}

// VisibilityPredicate builds a SQL predicate (with positional args appended to args)
// selecting rows p may read. Admins see everything.
func (s *Store[T, PT]) VisibilityPredicate(p *auth.Principal, args *[]any) string {
	if p.IsAdmin() {
		return "TRUE"
	}
	clauses := []string{"visibility IN ('PUBLIC', 'PUBLIC_APPROXIMATE_LOCATION')"}
	if p != nil {
		*args = append(*args, p.UserID)
		clauses = append(clauses, fmt.Sprintf("owner_user_id = $%d", len(*args)))
		if s.HasOrg && len(p.Members) > 0 {
			var orgs, research []string
			for _, m := range p.Members {
				orgs = append(orgs, m.OrgID)
				switch m.Role {
				case authz.RoleOrgAdmin, authz.RoleResearcher, authz.RoleReviewer, authz.RoleProfessionalDiver:
					research = append(research, m.OrgID)
				}
			}
			*args = append(*args, orgs)
			clauses = append(clauses, fmt.Sprintf("(visibility = 'ORGANIZATION_ONLY' AND org_id = ANY($%d))", len(*args)))
			if len(research) > 0 {
				*args = append(*args, research)
				clauses = append(clauses, fmt.Sprintf("(visibility IN ('RESEARCH_ONLY', 'ORGANIZATION_ONLY') AND org_id = ANY($%d))", len(*args)))
			}
		}
	}
	return "(" + strings.Join(clauses, " OR ") + ")"
}

// Query describes a list query.
type Query struct {
	Where   []string // extra predicates using $N placeholders already appended to Args
	Args    []any
	OrderBy string // defaults to "id DESC"
	Page    httpx.Page
}

// Where1 appends a predicate whose single `?` is replaced by the next positional argument.
func (qd *Query) Where1(predicate string, arg any) {
	qd.Args = append(qd.Args, arg)
	qd.Where = append(qd.Where, strings.ReplaceAll(predicate, "?", fmt.Sprintf("$%d", len(qd.Args))))
}

// List returns a visible page. Rows are double-checked with authz.CanRead and redacted.
func (s *Store[T, PT]) List(ctx context.Context, q postgres.Querier, p *auth.Principal, qd Query) (httpx.List[*T], error) {
	args := qd.Args
	where := append([]string{"deleted_at IS NULL", s.VisibilityPredicate(p, &args)}, qd.Where...)
	if qd.Page.After != "" {
		args = append(args, qd.Page.After)
		where = append(where, fmt.Sprintf("id < $%d", len(args)))
	}
	order := qd.OrderBy
	if order == "" {
		order = "id DESC"
	}
	args = append(args, qd.Page.Limit+1)
	sql := fmt.Sprintf(`SELECT * FROM %s WHERE %s ORDER BY %s LIMIT $%d`, s.Table, strings.Join(where, " AND "), order, len(args))
	rows, err := postgres.Many[T](ctx, q, sql, args...)
	if err != nil {
		return httpx.List[*T]{}, err
	}
	out := make([]*T, 0, len(rows))
	for i := range rows {
		rec := &rows[i]
		pt := PT(rec)
		if !authz.CanRead(p, pt.Scope()) {
			continue
		}
		if s.Redact != nil {
			s.Redact(p, pt)
		}
		out = append(out, rec)
	}
	return httpx.NewList(out, qd.Page, func(r *T) string { return PT(r).GetID() }), nil
}

// ApplyResult reports what Apply did.
type ApplyResult struct {
	Created bool
	// Conflict is set (and err is ErrConflict) when base version does not match; it carries
	// the current server record so clients can resolve explicitly.
	Conflict any
}

// Apply creates or updates a record with optimistic concurrency.
//
// baseVersion 0 means "create"; otherwise it must equal the stored version. The caller's
// change id is recorded for idempotent replays: when changeID is already in the log, the call
// is a no-op returning the stored record.
func (s *Store[T, PT]) Apply(ctx context.Context, q postgres.Querier, p *auth.Principal, in PT, baseVersion int, changeID string) (*T, ApplyResult, error) {
	return s.apply(ctx, q, p, in, baseVersion, changeID, true)
}

// ApplyAuthorized updates an existing record on behalf of p after the caller has already
// authorized the specific change (for example a reviewer setting a verification state on a
// record they may review but not edit). The change is still versioned and logged with p as
// actor; it never creates records.
func (s *Store[T, PT]) ApplyAuthorized(ctx context.Context, q postgres.Querier, p *auth.Principal, in PT, baseVersion int) (*T, ApplyResult, error) {
	if baseVersion == 0 {
		return nil, ApplyResult{}, httpx.Invalid("version", "ApplyAuthorized only updates existing records")
	}
	return s.apply(ctx, q, p, in, baseVersion, "", false)
}

func (s *Store[T, PT]) apply(ctx context.Context, q postgres.Querier, p *auth.Principal, in PT, baseVersion int, changeID string, checkWrite bool) (*T, ApplyResult, error) {
	if changeID != "" {
		if _, done, err := ChangeExists(ctx, q, changeID); err != nil {
			return nil, ApplyResult{}, err
		} else if done {
			rec, err := postgres.Get[T](ctx, q, s.Table, in.GetID())
			if err != nil {
				return nil, ApplyResult{}, err
			}
			return &rec, ApplyResult{}, nil
		}
	}
	if in.GetID() == "" {
		in.SetID(ids.New())
	} else if !ids.Valid(in.GetID()) {
		return nil, ApplyResult{}, httpx.Invalid("id", "must be a UUID")
	}

	existing, err := postgres.Get[T](ctx, q, s.Table, in.GetID())
	switch {
	case errors.Is(err, postgres.ErrNotFound):
		if baseVersion != 0 {
			return nil, ApplyResult{}, fmt.Errorf("%w: record does not exist", httpx.ErrNotFound)
		}
		if p == nil {
			return nil, ApplyResult{}, httpx.ErrUnauthorized
		}
		if s.OnCreate != nil {
			s.OnCreate(p, in)
		}
		if err := in.Validate(); err != nil {
			return nil, ApplyResult{}, err
		}
		if err := s.CanCreate(p, in); err != nil {
			return nil, ApplyResult{}, err
		}
		if err := s.checkOrg(p, "", in); err != nil {
			return nil, ApplyResult{}, err
		}
		setAudit(in, 1)
		if err := postgres.Insert(ctx, q, s.Table, in); err != nil {
			return nil, ApplyResult{}, err
		}
		rec, err := postgres.Get[T](ctx, q, s.Table, in.GetID())
		if err != nil {
			return nil, ApplyResult{}, err
		}
		if err := s.log(ctx, q, p, PT(&rec), changeID, "UPSERT"); err != nil {
			return nil, ApplyResult{}, err
		}
		return &rec, ApplyResult{Created: true}, nil
	case err != nil:
		return nil, ApplyResult{}, err
	}

	ex := PT(&existing)
	if !authz.CanRead(p, ex.Scope()) {
		return nil, ApplyResult{}, httpx.ErrNotFound
	}
	if ex.GetVersion() != baseVersion {
		return &existing, ApplyResult{Conflict: &existing}, httpx.ErrConflict
	}
	if s.OnUpdate != nil {
		s.OnUpdate(p, ex, in)
	}
	if err := in.Validate(); err != nil {
		return nil, ApplyResult{}, err
	}
	canUpdate := s.CanUpdate
	if canUpdate == nil {
		canUpdate = func(p *auth.Principal, existing, _ PT) error {
			if !authz.CanWrite(p, existing.Scope()) {
				return httpx.ErrForbidden
			}
			return nil
		}
	}
	if checkWrite {
		if err := canUpdate(p, ex, in); err != nil {
			return nil, ApplyResult{}, err
		}
	}
	if err := s.checkOrg(p, ex.Scope().OrgID, in); err != nil {
		return nil, ApplyResult{}, err
	}
	if err := postgres.Update(ctx, q, s.Table, in, baseVersion); err != nil {
		if errors.Is(err, postgres.ErrVersionConflict) {
			cur, _ := postgres.Get[T](ctx, q, s.Table, in.GetID())
			return &cur, ApplyResult{Conflict: &cur}, httpx.ErrConflict
		}
		return nil, ApplyResult{}, err
	}
	rec, err := postgres.Get[T](ctx, q, s.Table, in.GetID())
	if err != nil {
		return nil, ApplyResult{}, err
	}
	if err := s.log(ctx, q, p, PT(&rec), changeID, "UPSERT"); err != nil {
		return nil, ApplyResult{}, err
	}
	return &rec, ApplyResult{}, nil
}

// checkOrg refuses attaching a record to an organization the principal does not belong to
// (it would place the record in that organization's views and review queues).
func (s *Store[T, PT]) checkOrg(p *auth.Principal, previousOrg string, in PT) error {
	org := in.Scope().OrgID
	if !s.HasOrg || org == "" || org == previousOrg || p.IsAdmin() || p.RoleIn(org) != "" {
		return nil
	}
	return fmt.Errorf("%w: not a member of organization %s", httpx.ErrForbidden, org)
}

// Delete soft-deletes a record the principal may write.
func (s *Store[T, PT]) Delete(ctx context.Context, q postgres.Querier, p *auth.Principal, id, changeID string) error {
	rec, err := postgres.Get[T](ctx, q, s.Table, id)
	if err != nil {
		return err
	}
	pt := PT(&rec)
	if !authz.CanRead(p, pt.Scope()) {
		return httpx.ErrNotFound
	}
	if !authz.CanWrite(p, pt.Scope()) {
		return httpx.ErrForbidden
	}
	v, err := postgres.SoftDelete(ctx, q, s.Table, id)
	if err != nil {
		return err
	}
	sc := pt.Scope()
	return RecordChange(ctx, q, Change{
		ChangeID: changeID, EntityType: s.Type, EntityID: id, Version: v, Operation: "DELETE",
		Payload: map[string]any{"id": id, "deleted": true}, ActorUserID: p.UserID,
		OwnerUserID: sc.OwnerUserID, OrgID: sc.OrgID, ProjectID: s.projectOf(pt), Visibility: sc.Visibility,
	})
}

func (s *Store[T, PT]) projectOf(pt PT) string {
	if s.ProjectIDOf == nil {
		return ""
	}
	return s.ProjectIDOf(pt)
}

func (s *Store[T, PT]) log(ctx context.Context, q postgres.Querier, p *auth.Principal, rec PT, changeID, op string) error {
	sc := rec.Scope()
	actor := ""
	if p != nil {
		actor = p.UserID
	}
	return RecordChange(ctx, q, Change{
		ChangeID: changeID, EntityType: s.Type, EntityID: rec.GetID(), Version: rec.GetVersion(), Operation: op,
		Payload: rec, ActorUserID: actor, OwnerUserID: sc.OwnerUserID, OrgID: sc.OrgID,
		ProjectID: s.projectOf(rec), Visibility: sc.Visibility,
	})
}

func setAudit(in Record, version int) {
	type auditor interface{ setAudit(int) }
	if a, ok := in.(auditor); ok {
		a.setAudit(version)
	}
}

func (b *Base) setAudit(version int) {
	now := time.Now().UTC()
	b.Version = version
	b.CreatedAt = now
	b.UpdatedAt = now
	b.DeletedAt = nil
}

// Patch merges a JSON object onto a copy of existing, returning the merged record. Fields
// not present in patch keep their stored values.
func Patch[T any](existing *T, patch json.RawMessage) (*T, error) {
	cp := *existing
	dec := json.NewDecoder(strings.NewReader(string(patch)))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&cp); err != nil {
		return nil, httpx.Invalid("body", err.Error())
	}
	return &cp, nil
}
