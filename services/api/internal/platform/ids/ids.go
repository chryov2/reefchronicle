// Package ids generates UUIDv7 identifiers (time-ordered, globally unique, client-generable).
package ids

import (
	"regexp"

	"github.com/google/uuid"
)

var uuidRe = regexp.MustCompile(`^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$`)

// New returns a new UUIDv7 string.
func New() string {
	id, err := uuid.NewV7()
	if err != nil {
		return uuid.New().String()
	}
	return id.String()
}

// Valid reports whether s looks like a UUID (any version); clients may generate ids offline.
func Valid(s string) bool { return uuidRe.MatchString(s) }
