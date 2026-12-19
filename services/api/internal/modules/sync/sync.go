// Package sync implements the desktop ↔ API synchronization protocol: idempotent batched
// pushes with per-change version checks and conflict reporting, and a cursor-based pull of
// changes visible to the caller (docs/architecture/sync.md).
package sync

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"strconv"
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

// Beginner starts transactions (satisfied by *pgxpool.Pool).
type Beginner interface {
	postgres.Querier
	Begin(ctx context.Context) (pgx.Tx, error)
}

// Applier applies one entity type's changes.
type Applier interface {
	Apply(ctx context.Context, q postgres.Querier, p *auth.Principal, entityID string, baseVersion int, payload json.RawMessage, changeID string) (version int, current any, err error)
	Delete(ctx context.Context, q postgres.Querier, p *auth.Principal, entityID, changeID string) (version int, err error)
	// Redact prepares a pulled payload for the viewer (location generalization).
	Redact(p *auth.Principal, payload json.RawMessage) json.RawMessage
}

// StoreApplier adapts an entity.Store.
type StoreApplier[T any, PT interface {
	*T
	entity.Record
}] struct {
	Store *entity.Store[T, PT]
	// Prepare may fill server-derived fields (org_id from project_id) before applying.
	Prepare func(ctx context.Context, q postgres.Querier, in PT) error
}

// Apply implements Applier.
func (a *StoreApplier[T, PT]) Apply(ctx context.Context, q postgres.Querier, p *auth.Principal, entityID string, baseVersion int, payload json.RawMessage, changeID string) (int, any, error) {
	var in T
	if baseVersion > 0 {
		// Updates merge onto the stored record so partial payloads keep unspecified fields.
		existing, err := postgres.Get[T](ctx, q, a.Store.Table, entityID)
		if err == nil {
			merged, perr := entity.Patch(&existing, payload)
			if perr != nil {
				return 0, nil, perr
			}
			in = *merged
		} else if !errors.Is(err, postgres.ErrNotFound) {
			return 0, nil, err
		}
	} else {
		dec := json.NewDecoder(bytesReader(payload))
		dec.DisallowUnknownFields()
		if err := dec.Decode(&in); err != nil {
			return 0, nil, httpx.Invalid("payload", err.Error())
		}
	}
	pt := PT(&in)
	pt.SetID(entityID)
	if a.Prepare != nil {
		if err := a.Prepare(ctx, q, pt); err != nil {
			return 0, nil, err
		}
	}
	rec, res, err := a.Store.Apply(ctx, q, p, pt, baseVersion, changeID)
	if err != nil {
		return 0, res.Conflict, err
	}
	return PT(rec).GetVersion(), nil, nil
}

// Delete implements Applier.
func (a *StoreApplier[T, PT]) Delete(ctx context.Context, q postgres.Querier, p *auth.Principal, entityID, changeID string) (int, error) {
	if err := a.Store.Delete(ctx, q, p, entityID, changeID); err != nil {
		return 0, err
	}
	rec, err := postgres.One[T](ctx, q, fmt.Sprintf(`SELECT * FROM %s WHERE id = $1`, a.Store.Table), entityID)
	if err != nil {
		return 0, nil
	}
	return PT(&rec).GetVersion(), nil
}

// Redact implements Applier.
func (a *StoreApplier[T, PT]) Redact(p *auth.Principal, payload json.RawMessage) json.RawMessage {
	if a.Store.Redact == nil {
		return payload
	}
	var rec T
	if json.Unmarshal(payload, &rec) != nil {
		return payload
	}
	pt := PT(&rec)
	if !authz.CanRead(p, pt.Scope()) {
		return nil
	}
	a.Store.Redact(p, pt)
	out, err := json.Marshal(rec)
	if err != nil {
		return payload
	}
	return out
}

// Change is one pushed mutation.
type Change struct {
	ChangeID    string          `json:"change_id"`
	EntityType  string          `json:"entity_type"`
	EntityID    string          `json:"entity_id"`
	Operation   string          `json:"operation"`
	BaseVersion int             `json:"base_version"`
	Payload     json.RawMessage `json:"payload,omitempty"`
}

// Result reports what happened to one change.
type Result struct {
	ChangeID string          `json:"change_id"`
	Status   string          `json:"status"` // applied | conflict | rejected
	Version  int             `json:"version,omitempty"`
	Current  any             `json:"current,omitempty"`
	Error    *httpx.Problem  `json:"error,omitempty"`
	Payload  json.RawMessage `json:"-"`
}

// PushRequest is a batch of changes.
type PushRequest struct {
	Changes []Change `json:"changes"`
}

// Validate implements httpx.Validator.
func (r *PushRequest) Validate() error {
	var errs httpx.Errs
	if len(r.Changes) == 0 {
		errs.Add("changes", "must contain at least one change")
	}
	if len(r.Changes) > 500 {
		errs.Add("changes", "must contain at most 500 changes")
	}
	for i, c := range r.Changes {
		pre := fmt.Sprintf("changes[%d].", i)
		if !ids.Valid(c.ChangeID) {
			errs.Add(pre+"change_id", "must be a UUID")
		}
		if !ids.Valid(c.EntityID) {
			errs.Add(pre+"entity_id", "must be a UUID")
		}
		errs.Require(pre+"entity_type", c.EntityType)
		errs.OneOf(pre+"operation", c.Operation, []string{"UPSERT", "DELETE"}, false)
		if c.Operation == "UPSERT" && len(c.Payload) == 0 {
			errs.Add(pre+"payload", "is required for UPSERT")
		}
		if c.BaseVersion < 0 {
			errs.Add(pre+"base_version", "must be >= 0")
		}
	}
	return errs.Err()
}

// PulledChange is one change feed entry.
type PulledChange struct {
	Seq        int64           `db:"seq" json:"seq"`
	ChangeID   string          `db:"change_id" json:"change_id"`
	EntityType string          `db:"entity_type" json:"entity_type"`
	EntityID   string          `db:"entity_id" json:"entity_id"`
	Version    int             `db:"version" json:"version"`
	Operation  string          `db:"operation" json:"operation"`
	Payload    json.RawMessage `db:"payload" json:"payload"`
	CreatedAt  time.Time       `db:"created_at" json:"created_at"`
}

// Service holds the applier registry.
type Service struct {
	DB       Beginner
	Appliers map[string]Applier
}

// Push applies a batch; each change is isolated in its own transaction.
func (s *Service) Push(ctx context.Context, p *auth.Principal, req PushRequest) ([]Result, error) {
	results := make([]Result, 0, len(req.Changes))
	for _, c := range req.Changes {
		results = append(results, s.applyOne(ctx, p, c))
	}
	return results, nil
}

func (s *Service) applyOne(ctx context.Context, p *auth.Principal, c Change) Result {
	res := Result{ChangeID: c.ChangeID}
	applier, ok := s.Appliers[c.EntityType]
	if !ok {
		res.Status = "rejected"
		res.Error = problem(http.StatusBadRequest, "unknown-entity-type", "entity_type is not synchronizable: "+c.EntityType)
		return res
	}
	tx, err := s.DB.Begin(ctx)
	if err != nil {
		res.Status = "rejected"
		res.Error = problem(http.StatusInternalServerError, "internal", "cannot begin transaction")
		return res
	}
	defer tx.Rollback(context.WithoutCancel(ctx)) //nolint:errcheck

	// Idempotency: a change already applied returns its recorded version.
	if v, done, err := entity.ChangeExists(ctx, tx, c.ChangeID); err == nil && done {
		res.Status, res.Version = "applied", v
		return res
	}

	var version int
	var current any
	switch c.Operation {
	case "DELETE":
		version, err = applier.Delete(ctx, tx, p, c.EntityID, c.ChangeID)
	default:
		version, current, err = applier.Apply(ctx, tx, p, c.EntityID, c.BaseVersion, c.Payload, c.ChangeID)
	}
	switch {
	case err == nil:
		if _, err := tx.Exec(ctx, `INSERT INTO sync_records (entity_type, entity_id, local_version, remote_version, last_synced_at, status)
			VALUES ($1,$2,$3,$4,now(),'SYNCED') ON CONFLICT (entity_type, entity_id) DO UPDATE SET local_version = EXCLUDED.local_version,
			remote_version = EXCLUDED.remote_version, last_synced_at = now(), status = 'SYNCED'`, c.EntityType, c.EntityID, c.BaseVersion, version); err != nil {
			res.Status = "rejected"
			res.Error = problem(http.StatusInternalServerError, "internal", "cannot record sync state")
			return res
		}
		if err := tx.Commit(ctx); err != nil {
			res.Status = "rejected"
			res.Error = problem(http.StatusInternalServerError, "internal", "commit failed")
			return res
		}
		res.Status, res.Version = "applied", version
	case errors.Is(err, httpx.ErrConflict):
		res.Status = "conflict"
		res.Current = current
		if v, ok := versionOf(current); ok {
			res.Version = v
		}
	case errors.Is(err, httpx.ErrDuplicate):
		// e.g. a readable entity code already used in the project.
		res.Status = "conflict"
		res.Error = problem(http.StatusConflict, "duplicate", "a record with the same unique key (such as an entity code) already exists in this scope")
	default:
		res.Status = "rejected"
		res.Error = toProblem(err)
	}
	return res
}

func versionOf(v any) (int, bool) {
	if v == nil {
		return 0, false
	}
	raw, err := json.Marshal(v)
	if err != nil {
		return 0, false
	}
	var m struct {
		Version int `json:"version"`
	}
	if json.Unmarshal(raw, &m) != nil {
		return 0, false
	}
	return m.Version, m.Version > 0
}

// Pull returns changes after cursor that the caller may see.
func (s *Service) Pull(ctx context.Context, p *auth.Principal, cursor int64, limit int, types []string) ([]PulledChange, int64, bool, error) {
	args := []any{cursor, limit + 1}
	where := "seq > $1"
	if !p.IsAdmin() {
		args = append(args, p.UserID)
		vis := fmt.Sprintf("(owner_user_id = $%d OR actor_user_id = $%d OR visibility IN ('PUBLIC','PUBLIC_APPROXIMATE_LOCATION')", len(args), len(args))
		if len(p.Members) > 0 {
			var orgs, research []string
			for _, m := range p.Members {
				orgs = append(orgs, m.OrgID)
				switch m.Role {
				case authz.RoleOrgAdmin, authz.RoleResearcher, authz.RoleReviewer, authz.RoleProfessionalDiver:
					research = append(research, m.OrgID)
				}
			}
			args = append(args, orgs)
			vis += fmt.Sprintf(" OR (visibility = 'ORGANIZATION_ONLY' AND org_id = ANY($%d))", len(args))
			if len(research) > 0 {
				args = append(args, research)
				vis += fmt.Sprintf(" OR (visibility IN ('ORGANIZATION_ONLY','RESEARCH_ONLY') AND org_id = ANY($%d))", len(args))
			}
		}
		where += " AND " + vis + ")"
	}
	if len(types) > 0 {
		args = append(args, types)
		where += fmt.Sprintf(" AND entity_type = ANY($%d)", len(args))
	}
	rows, err := postgres.Many[PulledChange](ctx, s.DB, `SELECT seq, change_id, entity_type, entity_id, version, operation, payload, created_at
		FROM sync_changes WHERE `+where+` ORDER BY seq ASC LIMIT $2`, args...)
	if err != nil {
		return nil, cursor, false, err
	}
	more := len(rows) > limit
	if more {
		rows = rows[:limit]
	}
	out := make([]PulledChange, 0, len(rows))
	next := cursor
	for _, r := range rows {
		next = r.Seq
		if a, ok := s.Appliers[r.EntityType]; ok && r.Operation == "UPSERT" {
			if red := a.Redact(p, r.Payload); red == nil {
				continue
			} else {
				r.Payload = red
			}
		}
		out = append(out, r)
	}
	return out, next, more, nil
}

// Handler serves /sync.
type Handler struct {
	Service *Service
}

// Routes mounts push/pull.
func (h *Handler) Routes(r chi.Router) {
	r.Post("/sync/push", h.push)
	r.Get("/sync/pull", h.pull)
	r.Get("/sync/status", h.status)
}

func (h *Handler) push(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var req PushRequest
	if err := httpx.DecodeValid(r, &req); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	results, err := h.Service.Push(r.Context(), p, req)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	var seq int64
	_ = h.Service.DB.QueryRow(r.Context(), `SELECT COALESCE(max(seq), 0) FROM sync_changes`).Scan(&seq)
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"results": results, "server_cursor": strconv.FormatInt(seq, 10)})
}

func (h *Handler) pull(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var cursor int64
	if c := r.URL.Query().Get("cursor"); c != "" {
		v, err := strconv.ParseInt(c, 10, 64)
		if err != nil || v < 0 {
			httpx.WriteError(w, r, httpx.Invalid("cursor", "must be a non-negative integer"))
			return
		}
		cursor = v
	}
	limit, err := httpx.QueryInt(r, "limit", 200)
	if err != nil || limit <= 0 || limit > 1000 {
		httpx.WriteError(w, r, httpx.Invalid("limit", "must be between 1 and 1000"))
		return
	}
	var types []string
	if t := r.URL.Query()["entity_type"]; len(t) > 0 {
		types = t
	}
	changes, next, more, err := h.Service.Pull(r.Context(), p, cursor, limit, types)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"changes": changes, "next_cursor": strconv.FormatInt(next, 10), "has_more": more})
}

func (h *Handler) status(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var seq int64
	_ = h.Service.DB.QueryRow(r.Context(), `SELECT COALESCE(max(seq), 0) FROM sync_changes`).Scan(&seq)
	types := make([]string, 0, len(h.Service.Appliers))
	for k := range h.Service.Appliers {
		types = append(types, k)
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"server_cursor": strconv.FormatInt(seq, 10), "entity_types": types, "server_time": time.Now().UTC()})
}

func problem(status int, slug, detail string) *httpx.Problem {
	return &httpx.Problem{Type: "https://reefchronicle.org/problems/" + slug, Title: http.StatusText(status), Status: status, Detail: detail}
}

func toProblem(err error) *httpx.Problem {
	var ve *httpx.ValidationError
	switch {
	case errors.As(err, &ve):
		p := problem(http.StatusBadRequest, "validation", "The change is invalid.")
		p.Errors = ve.Fields
		return p
	case errors.Is(err, httpx.ErrForbidden):
		return problem(http.StatusForbidden, "forbidden", "You may not change this record.")
	case errors.Is(err, httpx.ErrNotFound):
		return problem(http.StatusNotFound, "not-found", "The record does not exist or is not visible to you.")
	case errors.Is(err, httpx.ErrUnauthorized):
		return problem(http.StatusUnauthorized, "unauthorized", "Authentication is required.")
	case postgres.IsForeignKeyViolation(err):
		return problem(http.StatusUnprocessableEntity, "missing-reference",
			"The change references a record that does not exist on the server (push the parent first).")
	default:
		return problem(http.StatusInternalServerError, "internal", "The change could not be applied.")
	}
}
