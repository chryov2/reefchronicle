package httpx

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"strings"
	"time"
)

// MaxBodyBytes bounds JSON request bodies (sync batches included).
const MaxBodyBytes = 4 << 20

// Decode reads a JSON body into dst, rejecting unknown fields and oversized payloads.
func Decode(r *http.Request, dst any) error {
	if ct := r.Header.Get("Content-Type"); ct != "" && !strings.HasPrefix(ct, "application/json") {
		return Invalid("body", "Content-Type must be application/json")
	}
	dec := json.NewDecoder(io.LimitReader(r.Body, MaxBodyBytes))
	dec.DisallowUnknownFields()
	if err := dec.Decode(dst); err != nil {
		var ute *json.UnmarshalTypeError
		var se *json.SyntaxError
		switch {
		case errors.As(err, &ute):
			return Invalid(ute.Field, "has the wrong type")
		case errors.As(err, &se):
			return Invalid("body", "malformed JSON")
		case errors.Is(err, io.EOF):
			return Invalid("body", "is required")
		default:
			msg := err.Error()
			if strings.HasPrefix(msg, "json: unknown field ") {
				return Invalid(strings.Trim(strings.TrimPrefix(msg, "json: unknown field "), `"`), "is not a known field")
			}
			return Invalid("body", msg)
		}
	}
	if dec.More() {
		return Invalid("body", "must contain a single JSON object")
	}
	return nil
}

// Validator is implemented by request bodies that validate themselves.
type Validator interface{ Validate() error }

// DecodeValid decodes and validates.
func DecodeValid(r *http.Request, dst Validator) error {
	if err := Decode(r, dst); err != nil {
		return err
	}
	return dst.Validate()
}

// Errs accumulates field errors.
type Errs struct{ fields []FieldError }

// Add records an error for a field.
func (e *Errs) Add(field, msg string) {
	e.fields = append(e.fields, FieldError{Field: field, Message: msg})
}

// Require adds an error when s is blank.
func (e *Errs) Require(field, s string) {
	if strings.TrimSpace(s) == "" {
		e.Add(field, "is required")
	}
}

// OneOf adds an error when s is not in allowed (blank is accepted when optional is true).
func (e *Errs) OneOf(field, s string, allowed []string, optional bool) {
	if s == "" && optional {
		return
	}
	for _, a := range allowed {
		if a == s {
			return
		}
	}
	e.Add(field, fmt.Sprintf("must be one of %s", strings.Join(allowed, ", ")))
}

// Range adds an error when v (if set) is outside [lo, hi].
func (e *Errs) Range(field string, v *float64, lo, hi float64) {
	if v != nil && (*v < lo || *v > hi) {
		e.Add(field, fmt.Sprintf("must be between %g and %g", lo, hi))
	}
}

// Err returns a ValidationError or nil.
func (e *Errs) Err() error {
	if len(e.fields) == 0 {
		return nil
	}
	return &ValidationError{Fields: e.fields}
}

// QueryInt parses an optional integer query parameter.
func QueryInt(r *http.Request, name string, def int) (int, error) {
	s := r.URL.Query().Get(name)
	if s == "" {
		return def, nil
	}
	v, err := strconv.Atoi(s)
	if err != nil {
		return 0, Invalid(name, "must be an integer")
	}
	return v, nil
}

// QueryFloat parses an optional float query parameter.
func QueryFloat(r *http.Request, name string) (*float64, error) {
	s := r.URL.Query().Get(name)
	if s == "" {
		return nil, nil
	}
	v, err := strconv.ParseFloat(s, 64)
	if err != nil {
		return nil, Invalid(name, "must be a number")
	}
	return &v, nil
}

// QueryTime parses an optional RFC 3339 query parameter.
func QueryTime(r *http.Request, name string) (*time.Time, error) {
	s := r.URL.Query().Get(name)
	if s == "" {
		return nil, nil
	}
	t, err := time.Parse(time.RFC3339, s)
	if err != nil {
		return nil, Invalid(name, "must be an RFC 3339 timestamp")
	}
	return &t, nil
}

// ReadBody reads and buffers the request body (bounded), leaving r usable for Replay.
func ReadBody(r *http.Request) ([]byte, error) {
	body, err := io.ReadAll(io.LimitReader(r.Body, MaxBodyBytes))
	if err != nil {
		return nil, Invalid("body", "cannot read body")
	}
	_ = r.Body.Close()
	r.Body = io.NopCloser(bytes.NewReader(body))
	return body, nil
}

// Replay replaces the request body with the JSON encoding of v so a downstream handler can
// decode it again (used to inject server-resolved fields such as org_id).
func Replay(r *http.Request, v any) {
	raw, _ := json.Marshal(v)
	r.Body = io.NopCloser(bytes.NewReader(raw))
	r.ContentLength = int64(len(raw))
	r.Header.Set("Content-Type", "application/json")
}
