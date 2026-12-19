// Package httpx holds HTTP helpers shared by all modules: problem responses (RFC 9457), JSON
// decoding with validation errors, pagination cursors and common parameter parsing.
package httpx

import (
	"encoding/json"
	"errors"
	"log/slog"
	"net/http"

	"github.com/go-chi/chi/v5/middleware"

	"reefchronicle/services/api/internal/platform/postgres"
)

// FieldError describes one invalid request field.
type FieldError struct {
	Field   string `json:"field"`
	Message string `json:"message"`
}

// Problem is an RFC 9457 problem details body.
type Problem struct {
	Type     string       `json:"type"`
	Title    string       `json:"title"`
	Status   int          `json:"status"`
	Detail   string       `json:"detail,omitempty"`
	Instance string       `json:"instance,omitempty"`
	Errors   []FieldError `json:"errors,omitempty"`
	// Current carries the server's current record on version conflicts so clients can
	// resolve the conflict explicitly (never last-write-wins).
	Current any `json:"current,omitempty"`
}

const problemBase = "https://reefchronicle.org/problems/"

// WriteProblem sends a problem+json response.
func WriteProblem(w http.ResponseWriter, r *http.Request, status int, slug, detail string, fields ...FieldError) {
	p := Problem{
		Type:   problemBase + slug,
		Title:  http.StatusText(status),
		Status: status,
		Detail: detail,
		Errors: fields,
	}
	if r != nil {
		p.Instance = r.URL.Path
		if id := middleware.GetReqID(r.Context()); id != "" {
			w.Header().Set("X-Request-Id", id)
		}
	}
	w.Header().Set("Content-Type", "application/problem+json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(p)
}

// ValidationError carries field errors from request validation.
type ValidationError struct{ Fields []FieldError }

func (e *ValidationError) Error() string {
	if len(e.Fields) == 0 {
		return "validation failed"
	}
	return "validation failed: " + e.Fields[0].Field + " " + e.Fields[0].Message
}

// Invalid builds a ValidationError for one field.
func Invalid(field, message string) error {
	return &ValidationError{Fields: []FieldError{{Field: field, Message: message}}}
}

// Errors recognised by WriteError.
var (
	ErrForbidden     = errors.New("forbidden")
	ErrUnauthorized  = errors.New("unauthorized")
	ErrNotFound      = postgres.ErrNotFound
	ErrConflict      = postgres.ErrVersionConflict
	ErrDuplicate     = postgres.ErrDuplicate
	ErrUnprocessable = errors.New("unprocessable")
	ErrUpstream      = errors.New("upstream unavailable")
)

// WriteConflict reports a version conflict together with the current server record.
func WriteConflict(w http.ResponseWriter, r *http.Request, current any) {
	p := Problem{
		Type: problemBase + "version-conflict", Title: http.StatusText(http.StatusConflict), Status: http.StatusConflict,
		Detail:  "The resource was modified concurrently; reload and retry with the current version.",
		Current: current,
	}
	if r != nil {
		p.Instance = r.URL.Path
	}
	w.Header().Set("Content-Type", "application/problem+json")
	w.WriteHeader(http.StatusConflict)
	_ = json.NewEncoder(w).Encode(p)
}

// WriteError maps domain errors onto problem responses. Unknown errors are logged and
// reported as 500 without leaking details.
func WriteError(w http.ResponseWriter, r *http.Request, err error) {
	var ve *ValidationError
	switch {
	case errors.As(err, &ve):
		WriteProblem(w, r, http.StatusBadRequest, "validation", "The request is invalid.", ve.Fields...)
	case errors.Is(err, ErrUnauthorized):
		w.Header().Set("WWW-Authenticate", `Bearer realm="reefchronicle"`)
		WriteProblem(w, r, http.StatusUnauthorized, "unauthorized", "Authentication is required.")
	case errors.Is(err, ErrForbidden):
		WriteProblem(w, r, http.StatusForbidden, "forbidden", "You do not have access to this resource.")
	case errors.Is(err, ErrNotFound):
		WriteProblem(w, r, http.StatusNotFound, "not-found", "The resource does not exist or is not visible to you.")
	case errors.Is(err, ErrConflict):
		WriteProblem(w, r, http.StatusConflict, "version-conflict", "The resource was modified concurrently; reload and retry with the current version.")
	case errors.Is(err, ErrDuplicate):
		WriteProblem(w, r, http.StatusConflict, "duplicate", "A resource with the same unique key already exists.")
	case errors.Is(err, ErrUnprocessable):
		WriteProblem(w, r, http.StatusUnprocessableEntity, "unprocessable", err.Error())
	case errors.Is(err, ErrUpstream):
		WriteProblem(w, r, http.StatusBadGateway, "upstream", err.Error())
	default:
		slog.ErrorContext(r.Context(), "unhandled error", "error", err, "path", r.URL.Path,
			"request_id", middleware.GetReqID(r.Context()))
		WriteProblem(w, r, http.StatusInternalServerError, "internal", "An internal error occurred.")
	}
}

// WriteJSON sends a JSON body.
func WriteJSON(w http.ResponseWriter, status int, body any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(body)
}
