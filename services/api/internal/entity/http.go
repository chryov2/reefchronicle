package entity

import (
	"encoding/json"
	"errors"
	"net/http"
	"strconv"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Handlers exposes a Store as standard REST handlers.
//
//   - POST   collection      create (body may carry a client-generated id)
//   - GET    collection      list (limit/cursor + module filters)
//   - GET    item            read
//   - PUT    item            full update; body.version must equal the stored version
//   - PATCH  item            partial update; If-Match: "<version>" or body.version
//   - DELETE item            soft delete
type Handlers[T any, PT interface {
	*T
	Record
}] struct {
	Store *Store[T, PT]
	DB    postgres.Querier
	// Filters adds module-specific predicates from the query string. Optional.
	Filters func(r *http.Request, q *Query) error
	// AfterWrite runs after a successful create/update (e.g. provenance). Optional.
	AfterWrite func(r *http.Request, p *auth.Principal, rec *T, created bool)
}

// Create handles POST.
func (h *Handlers[T, PT]) Create(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var in T
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	rec, res, err := h.Store.Apply(r.Context(), h.DB, p, PT(&in), 0, "")
	if err != nil {
		if errors.Is(err, httpx.ErrNotFound) {
			// A create with an id that exists is reported as a duplicate.
			httpx.WriteError(w, r, httpx.ErrDuplicate)
			return
		}
		h.writeErr(w, r, err, res)
		return
	}
	if h.AfterWrite != nil {
		h.AfterWrite(r, p, rec, true)
	}
	httpx.WriteJSON(w, http.StatusCreated, rec)
}

// Get handles GET item.
func (h *Handlers[T, PT]) Get(w http.ResponseWriter, r *http.Request) {
	rec, err := h.Store.Get(r.Context(), h.DB, auth.FromContext(r.Context()), chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, rec)
}

// List handles GET collection.
func (h *Handlers[T, PT]) List(w http.ResponseWriter, r *http.Request) {
	page, err := httpx.ParsePage(r)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	q := Query{Page: page}
	if h.Filters != nil {
		if err := h.Filters(r, &q); err != nil {
			httpx.WriteError(w, r, err)
			return
		}
	}
	list, err := h.Store.List(r.Context(), h.DB, auth.FromContext(r.Context()), q)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, list)
}

// Put handles full updates.
func (h *Handlers[T, PT]) Put(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var in T
	if err := httpx.Decode(r, &in); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	pt := PT(&in)
	pt.SetID(chi.URLParam(r, "id"))
	base := pt.GetVersion()
	if v := ifMatch(r); v > 0 {
		base = v
	}
	if base <= 0 {
		httpx.WriteError(w, r, httpx.Invalid("version", "is required (current record version)"))
		return
	}
	rec, res, err := h.Store.Apply(r.Context(), h.DB, p, pt, base, "")
	if err != nil {
		h.writeErr(w, r, err, res)
		return
	}
	if h.AfterWrite != nil {
		h.AfterWrite(r, p, rec, false)
	}
	httpx.WriteJSON(w, http.StatusOK, rec)
}

// Patch handles partial updates.
func (h *Handlers[T, PT]) Patch(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var raw json.RawMessage
	if err := httpx.Decode(r, &raw); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	existing, err := h.Store.Get(r.Context(), h.DB, p, chi.URLParam(r, "id"))
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	base := ifMatch(r)
	var vb struct {
		Version int `json:"version"`
	}
	_ = json.Unmarshal(raw, &vb)
	if base == 0 {
		base = vb.Version
	}
	if base == 0 {
		httpx.WriteError(w, r, httpx.Invalid("version", "is required (If-Match header or body.version)"))
		return
	}
	merged, err := Patch(existing, raw)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	rec, res, err := h.Store.Apply(r.Context(), h.DB, p, PT(merged), base, "")
	if err != nil {
		h.writeErr(w, r, err, res)
		return
	}
	if h.AfterWrite != nil {
		h.AfterWrite(r, p, rec, false)
	}
	httpx.WriteJSON(w, http.StatusOK, rec)
}

// Delete handles soft deletes.
func (h *Handlers[T, PT]) Delete(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	if err := h.Store.Delete(r.Context(), h.DB, p, chi.URLParam(r, "id"), ""); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

// Mount registers the standard routes on r under "/" and "/{id}".
func (h *Handlers[T, PT]) Mount(r chi.Router) {
	r.Get("/", h.List)
	r.Post("/", h.Create)
	r.Get("/{id}", h.Get)
	r.Put("/{id}", h.Put)
	r.Patch("/{id}", h.Patch)
	r.Delete("/{id}", h.Delete)
}

func (h *Handlers[T, PT]) writeErr(w http.ResponseWriter, r *http.Request, err error, res ApplyResult) {
	if errors.Is(err, httpx.ErrConflict) && res.Conflict != nil {
		httpx.WriteConflict(w, r, res.Conflict)
		return
	}
	httpx.WriteError(w, r, err)
}

func ifMatch(r *http.Request) int {
	s := r.Header.Get("If-Match")
	if s == "" {
		return 0
	}
	s = trimQuotes(s)
	v, err := strconv.Atoi(s)
	if err != nil || v < 0 {
		return 0
	}
	return v
}

func trimQuotes(s string) string {
	if len(s) >= 2 && s[0] == '"' && s[len(s)-1] == '"' {
		return s[1 : len(s)-1]
	}
	return s
}
