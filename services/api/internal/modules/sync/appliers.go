package sync

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"time"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/platform/postgres"
)

func bytesReader(b []byte) io.Reader { return bytes.NewReader(b) }

// ProvenanceApplier appends provenance events (append-only; never updated or deleted).
type ProvenanceApplier struct{}

// Apply implements Applier.
func (ProvenanceApplier) Apply(ctx context.Context, q postgres.Querier, p *auth.Principal, entityID string, _ int, payload json.RawMessage, changeID string) (int, any, error) {
	var e provenance.Event
	if err := json.Unmarshal(payload, &e); err != nil {
		return 0, nil, httpx.Invalid("payload", err.Error())
	}
	e.ID = entityID
	if err := e.Validate(); err != nil {
		return 0, nil, err
	}
	if e.ActorType == "USER" && (e.ActorID == nil || *e.ActorID == "") {
		uid := p.UserID
		e.ActorID = &uid
	}
	if _, err := provenance.Record(ctx, q, e); err != nil {
		return 0, nil, err
	}
	return 1, nil, entity.RecordChange(ctx, q, entity.Change{ChangeID: changeID, EntityType: "provenance_event", EntityID: e.ID, Version: 1,
		Operation: "UPSERT", Payload: e, ActorUserID: p.UserID, OwnerUserID: p.UserID, Visibility: authz.Private})
}

// Delete implements Applier (refused: history is immutable).
func (ProvenanceApplier) Delete(context.Context, postgres.Querier, *auth.Principal, string, string) (int, error) {
	return 0, httpx.Invalid("operation", "provenance events cannot be deleted")
}

// Redact implements Applier.
func (ProvenanceApplier) Redact(_ *auth.Principal, payload json.RawMessage) json.RawMessage {
	return payload
}

// ReviewApplier appends reviews made offline on the desktop.
type ReviewApplier struct{}

type reviewPayload struct {
	SubjectType  string `json:"subject_type"`
	SubjectID    string `json:"subject_id"`
	ReviewerRole string `json:"reviewer_role"`
	FromState    string `json:"from_state"`
	ToState      string `json:"to_state"`
	Rationale    string `json:"rationale"`
	CreatedAt    string `json:"created_at"`
}

// Apply implements Applier. Offline reviews are recorded as the pushing user's own
// decision; organization roles are re-derived server-side, never trusted from the payload.
func (ReviewApplier) Apply(ctx context.Context, q postgres.Querier, p *auth.Principal, entityID string, _ int, payload json.RawMessage, changeID string) (int, any, error) {
	var in reviewPayload
	if err := json.Unmarshal(payload, &in); err != nil {
		return 0, nil, httpx.Invalid("payload", err.Error())
	}
	var errs httpx.Errs
	errs.Require("subject_type", in.SubjectType)
	errs.Require("subject_id", in.SubjectID)
	errs.OneOf("to_state", in.ToState, []string{"AI_UNVERIFIED", "USER_CONFIRMED", "COMMUNITY_REVIEWED", "EXPERT_VERIFIED", "REJECTED"}, false)
	if err := errs.Err(); err != nil {
		return 0, nil, err
	}
	role := "OWNER"
	if in.ToState == "COMMUNITY_REVIEWED" || in.ToState == "EXPERT_VERIFIED" {
		// Only members with review rights in some organization may push reviewer-grade states.
		allowed := p.IsAdmin()
		for _, m := range p.Members {
			if authz.CanReview(p, m.OrgID) {
				allowed, role = true, m.Role
				break
			}
		}
		if !allowed {
			return 0, nil, httpx.ErrForbidden
		}
	}
	created := time.Now().UTC()
	if t, err := time.Parse(time.RFC3339, in.CreatedAt); err == nil {
		created = t
	}
	if _, err := q.Exec(ctx, `INSERT INTO reviews (id, subject_type, subject_id, reviewer_user_id, reviewer_role, from_state, to_state, rationale, created_at)
		VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (id) DO NOTHING`, entityID, in.SubjectType, in.SubjectID, p.UserID, role, in.FromState, in.ToState, in.Rationale, created); err != nil {
		return 0, nil, err
	}
	return 1, nil, entity.RecordChange(ctx, q, entity.Change{ChangeID: changeID, EntityType: "review", EntityID: entityID, Version: 1, Operation: "UPSERT",
		Payload: map[string]any{"id": entityID, "subject_type": in.SubjectType, "subject_id": in.SubjectID, "reviewer_user_id": p.UserID, "reviewer_role": role,
			"from_state": in.FromState, "to_state": in.ToState, "rationale": in.Rationale, "created_at": created},
		ActorUserID: p.UserID, OwnerUserID: p.UserID, Visibility: authz.ResearchOnly})
}

// Delete implements Applier (refused).
func (ReviewApplier) Delete(context.Context, postgres.Querier, *auth.Principal, string, string) (int, error) {
	return 0, httpx.Invalid("operation", "reviews cannot be deleted")
}

// Redact implements Applier.
func (ReviewApplier) Redact(_ *auth.Principal, payload json.RawMessage) json.RawMessage {
	return payload
}

var _ = errors.New
