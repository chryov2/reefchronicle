package httpapi

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"testing"

	"github.com/go-chi/chi/v5"
)

type fakeDB struct{ err error }

func (f fakeDB) Ping(context.Context) error { return f.err }

func newTestRouter(db Pinger) http.Handler {
	return NewRouter(Deps{
		Logger:  slog.New(slog.NewTextHandler(io.Discard, nil)),
		Version: "test",
		DB:      db,
	})
}

func get(t *testing.T, h http.Handler, path string) (int, map[string]any) {
	t.Helper()
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, path, nil))
	if ct := rec.Header().Get("Content-Type"); ct != "application/json" {
		t.Fatalf("%s: Content-Type = %q", path, ct)
	}
	var body map[string]any
	if err := json.Unmarshal(rec.Body.Bytes(), &body); err != nil {
		t.Fatalf("%s: invalid JSON: %v", path, err)
	}
	return rec.Code, body
}

func TestHealthIsIndependentOfDatabase(t *testing.T) {
	code, body := get(t, newTestRouter(fakeDB{err: errors.New("down")}), "/health")
	if code != http.StatusOK || body["status"] != "ok" || body["version"] != "test" {
		t.Errorf("got %d %v", code, body)
	}
}

func TestReady(t *testing.T) {
	tests := []struct {
		name     string
		db       Pinger
		code     int
		status   string
		database string
	}{
		{"database ok", fakeDB{}, http.StatusOK, "ready", "ok"},
		{"database down", fakeDB{err: errors.New("refused")}, http.StatusServiceUnavailable, "not_ready", "unavailable"},
		{"no database configured", nil, http.StatusServiceUnavailable, "not_ready", "not_configured"},
	}
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			code, body := get(t, newTestRouter(tc.db), "/ready")
			checks, _ := body["checks"].(map[string]any)
			if code != tc.code || body["status"] != tc.status || checks["database"] != tc.database {
				t.Errorf("got %d %v", code, body)
			}
		})
	}
}

// Every registered route must be documented in the OpenAPI contract.
func TestRoutesAreDocumentedInOpenAPI(t *testing.T) {
	spec, err := os.ReadFile("../../openapi.yaml")
	if err != nil {
		t.Fatal(err)
	}
	router, ok := newTestRouter(nil).(chi.Routes)
	if !ok {
		t.Fatal("router does not implement chi.Routes")
	}
	err = chi.Walk(router, func(method, route string, _ http.Handler, _ ...func(http.Handler) http.Handler) error {
		if !strings.Contains(string(spec), "\n  "+route+":\n") {
			t.Errorf("%s %s is not documented in openapi.yaml", method, route)
		}
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
}
