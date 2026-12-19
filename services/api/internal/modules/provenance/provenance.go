// Package provenance records append-only provenance events and visibility policies, and
// serves them per subject. Nothing here is ever updated or deleted.
package provenance

import (
	"context"
	"encoding/json"
	"net/http"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/platform/ids"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Event is one provenance record (docs/architecture/domain-model.md).
type Event struct {
	ID                 string          `db:"id" json:"id"`
	SubjectType        string          `db:"subject_type" json:"subject_type"`
	SubjectID          string          `db:"subject_id" json:"subject_id"`
	EventType          string          `db:"event_type" json:"event_type"`
	ActorType          string          `db:"actor_type" json:"actor_type"`
	ActorID            *string         `db:"actor_id" json:"actor_id,omitempty"`
	ModelFamily        *string         `db:"model_family" json:"model_family,omitempty"`
	ModelVersion       *string         `db:"model_version" json:"model_version,omitempty"`
	Parameters         json.RawMessage `db:"parameters" json:"parameters,omitempty"`
	SourceMediaAssetID *string         `db:"source_media_asset_id" json:"source_media_asset_id,omitempty"`
	SourceTimeS        *float64        `db:"source_time_s" json:"source_time_s,omitempty"`
	SourceFrameIndex   *int            `db:"source_frame_index" json:"source_frame_index,omitempty"`
	Confidence         *float64        `db:"confidence" json:"confidence,omitempty"`
	Details            json.RawMessage `db:"details" json:"details,omitempty"`
	CreatedAt          time.Time       `db:"created_at" json:"created_at"`
}

// Policy is one visibility decision.
type Policy struct {
	ID                 string    `db:"id" json:"id"`
	SubjectType        string    `db:"subject_type" json:"subject_type"`
	SubjectID          string    `db:"subject_id" json:"subject_id"`
	Visibility         string    `db:"visibility" json:"visibility"`
	LocationPrecisionM *float64  `db:"location_precision_m" json:"location_precision_m,omitempty"`
	SetByUserID        *string   `db:"set_by_user_id" json:"set_by_user_id,omitempty"`
	CreatedAt          time.Time `db:"created_at" json:"created_at"`
}

var eventTypes = []string{"CREATED", "IMPORTED", "AI_GENERATED", "EDITED", "REVIEWED", "VISIBILITY_CHANGED", "SYNCED", "MATCH_DECIDED"}

// Validate checks an incoming event.
func (e *Event) Validate() error {
	var errs httpx.Errs
	errs.Require("subject_type", e.SubjectType)
	errs.Require("subject_id", e.SubjectID)
	errs.OneOf("event_type", e.EventType, eventTypes, false)
	errs.OneOf("actor_type", e.ActorType, []string{"USER", "MODEL", "SYSTEM"}, false)
	if e.ActorType == "MODEL" && (e.ModelFamily == nil || *e.ModelFamily == "") {
		errs.Add("model_family", "is required for MODEL actors")
	}
	return errs.Err()
}

// Record appends an event (id generated when empty) and returns it.
func Record(ctx context.Context, q postgres.Querier, e Event) (Event, error) {
	if e.ID == "" {
		e.ID = ids.New()
	}
	if e.CreatedAt.IsZero() {
		e.CreatedAt = time.Now().UTC()
	}
	_, err := q.Exec(ctx, `INSERT INTO provenance_events
		(id, subject_type, subject_id, event_type, actor_type, actor_id, model_family, model_version, parameters,
		 source_media_asset_id, source_time_s, source_frame_index, confidence, details, created_at)
		VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15) ON CONFLICT (id) DO NOTHING`,
		e.ID, e.SubjectType, e.SubjectID, e.EventType, e.ActorType, e.ActorID, e.ModelFamily, e.ModelVersion,
		nullJSON(e.Parameters), e.SourceMediaAssetID, e.SourceTimeS, e.SourceFrameIndex, e.Confidence, nullJSON(e.Details), e.CreatedAt)
	return e, err
}

// UserEvent is a convenience for user-initiated events.
func UserEvent(ctx context.Context, q postgres.Querier, p *auth.Principal, subjectType, subjectID, eventType string, details any) {
	if p == nil {
		return
	}
	raw, _ := json.Marshal(details)
	actor := p.UserID
	_, _ = Record(ctx, q, Event{SubjectType: subjectType, SubjectID: subjectID, EventType: eventType, ActorType: "USER", ActorID: &actor, Details: raw})
}

// RecordPolicy appends a visibility policy decision.
func RecordPolicy(ctx context.Context, q postgres.Querier, pol Policy) (Policy, error) {
	if pol.ID == "" {
		pol.ID = ids.New()
	}
	if pol.CreatedAt.IsZero() {
		pol.CreatedAt = time.Now().UTC()
	}
	_, err := q.Exec(ctx, `INSERT INTO visibility_policies (id, subject_type, subject_id, visibility, location_precision_m, set_by_user_id, created_at)
		VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (id) DO NOTHING`,
		pol.ID, pol.SubjectType, pol.SubjectID, pol.Visibility, pol.LocationPrecisionM, pol.SetByUserID, pol.CreatedAt)
	return pol, err
}

// ListEvents returns events for a subject, oldest first.
func ListEvents(ctx context.Context, q postgres.Querier, subjectType, subjectID string) ([]Event, error) {
	return postgres.Many[Event](ctx, q, `SELECT * FROM provenance_events WHERE subject_type = $1 AND subject_id = $2 ORDER BY created_at, id`, subjectType, subjectID)
}

// ListPolicies returns visibility history for a subject, oldest first.
func ListPolicies(ctx context.Context, q postgres.Querier, subjectType, subjectID string) ([]Policy, error) {
	return postgres.Many[Policy](ctx, q, `SELECT * FROM visibility_policies WHERE subject_type = $1 AND subject_id = $2 ORDER BY created_at, id`, subjectType, subjectID)
}

func nullJSON(raw json.RawMessage) any {
	if len(raw) == 0 {
		return nil
	}
	return raw
}

// CanReadSubject is provided by the router: it checks that the caller may read the subject
// record before provenance about it is disclosed.
type CanReadSubject func(ctx context.Context, p *auth.Principal, subjectType, subjectID string) (bool, error)

// Handler serves provenance endpoints.
type Handler struct {
	DB      postgres.Querier
	CanRead CanReadSubject
}

// Routes mounts /provenance/{subject_type}/{subject_id}/{events|visibility} and POST /provenance/events.
func (h *Handler) Routes(r chi.Router) {
	r.Get("/provenance/{subject_type}/{subject_id}/events", h.events)
	r.Get("/provenance/{subject_type}/{subject_id}/visibility", h.policies)
	r.Post("/provenance/events", h.create)
}

func (h *Handler) guard(w http.ResponseWriter, r *http.Request) (string, string, bool) {
	st, sid := chi.URLParam(r, "subject_type"), chi.URLParam(r, "subject_id")
	ok, err := h.CanRead(r.Context(), auth.FromContext(r.Context()), st, sid)
	if err != nil {
		httpx.WriteError(w, r, err)
		return "", "", false
	}
	if !ok {
		httpx.WriteError(w, r, httpx.ErrNotFound)
		return "", "", false
	}
	return st, sid, true
}

func (h *Handler) events(w http.ResponseWriter, r *http.Request) {
	st, sid, ok := h.guard(w, r)
	if !ok {
		return
	}
	evs, err := ListEvents(r.Context(), h.DB, st, sid)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": evs})
}

func (h *Handler) policies(w http.ResponseWriter, r *http.Request) {
	st, sid, ok := h.guard(w, r)
	if !ok {
		return
	}
	pols, err := ListPolicies(r.Context(), h.DB, st, sid)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusOK, map[string]any{"items": pols})
}

func (h *Handler) create(w http.ResponseWriter, r *http.Request) {
	p := auth.FromContext(r.Context())
	if p == nil {
		httpx.WriteError(w, r, httpx.ErrUnauthorized)
		return
	}
	var e Event
	if err := httpx.Decode(r, &e); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if err := e.Validate(); err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	ok, err := h.CanRead(r.Context(), p, e.SubjectType, e.SubjectID)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	if !ok {
		httpx.WriteError(w, r, httpx.ErrNotFound)
		return
	}
	if e.ActorType == "USER" {
		actor := p.UserID
		e.ActorID = &actor
	}
	out, err := Record(r.Context(), h.DB, e)
	if err != nil {
		httpx.WriteError(w, r, err)
		return
	}
	httpx.WriteJSON(w, http.StatusCreated, out)
}
