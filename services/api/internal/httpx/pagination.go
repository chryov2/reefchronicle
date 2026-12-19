package httpx

import (
	"encoding/base64"
	"net/http"
	"strings"
)

// Page is a keyset pagination request. Lists are ordered by id descending (ids are UUIDv7,
// so this is newest-first) and continue from the opaque cursor.
type Page struct {
	Limit  int
	After  string // decoded cursor: the last id of the previous page
	Cursor string // raw cursor as received
}

const (
	defaultLimit = 50
	maxLimit     = 200
)

// ParsePage reads limit and cursor from the query string.
func ParsePage(r *http.Request) (Page, error) {
	limit, err := QueryInt(r, "limit", defaultLimit)
	if err != nil {
		return Page{}, err
	}
	if limit <= 0 || limit > maxLimit {
		return Page{}, Invalid("limit", "must be between 1 and 200")
	}
	p := Page{Limit: limit, Cursor: r.URL.Query().Get("cursor")}
	if p.Cursor != "" {
		raw, err := base64.RawURLEncoding.DecodeString(p.Cursor)
		if err != nil || !strings.HasPrefix(string(raw), "id:") {
			return Page{}, Invalid("cursor", "is invalid")
		}
		p.After = strings.TrimPrefix(string(raw), "id:")
	}
	return p, nil
}

// EncodeCursor builds the cursor for continuing after id.
func EncodeCursor(id string) string {
	return base64.RawURLEncoding.EncodeToString([]byte("id:" + id))
}

// List is the response envelope for paginated collections.
type List[T any] struct {
	Items      []T    `json:"items"`
	NextCursor string `json:"next_cursor,omitempty"`
}

// NewList trims items to the page size and computes the next cursor. Callers must query
// limit+1 rows and pass an idOf accessor.
func NewList[T any](items []T, p Page, idOf func(T) string) List[T] {
	out := List[T]{Items: items}
	if len(items) > p.Limit {
		out.Items = items[:p.Limit]
		out.NextCursor = EncodeCursor(idOf(out.Items[len(out.Items)-1]))
	}
	if out.Items == nil {
		out.Items = []T{}
	}
	return out
}
