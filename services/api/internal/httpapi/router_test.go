package httpapi

import (
	"encoding/json"
	"io"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"os"
	"sort"
	"strings"
	"testing"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/config"
)

func testDeps(t *testing.T) Deps {
	t.Helper()
	cfg, err := config.Load(func(string) string { return "" })
	if err != nil {
		t.Fatal(err)
	}
	return Deps{Logger: slog.New(slog.NewTextHandler(io.Discard, nil)), Version: "test", Config: cfg}
}

func TestHealthWorksWithoutDatabase(t *testing.T) {
	h := NewRouter(testDeps(t))
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/health", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("health: %d %s", rec.Code, rec.Body)
	}
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/ready", nil))
	var body map[string]any
	_ = json.Unmarshal(rec.Body.Bytes(), &body)
	if rec.Code != http.StatusServiceUnavailable || body["status"] != "not_ready" {
		t.Fatalf("ready without db: %d %v", rec.Code, body)
	}
}

func TestDataRoutesAnswer503WithoutDatabase(t *testing.T) {
	h := NewRouter(testDeps(t))
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/dives", nil))
	if rec.Code != http.StatusServiceUnavailable || rec.Header().Get("Content-Type") != "application/problem+json" {
		t.Fatalf("expected 503 problem, got %d %s", rec.Code, rec.Header().Get("Content-Type"))
	}
}

// Every registered route must be documented in the OpenAPI contract.
func TestRoutesAreDocumentedInOpenAPI(t *testing.T) {
	spec, err := os.ReadFile("../../openapi.yaml")
	if err != nil {
		t.Fatal(err)
	}
	router, ok := NewRouter(testDeps(t)).(chi.Routes)
	if !ok {
		t.Fatal("router does not implement chi.Routes")
	}
	var missing []string
	seen := map[string]bool{}
	err = chi.Walk(router, func(method, route string, _ http.Handler, _ ...func(http.Handler) http.Handler) error {
		route = strings.TrimSuffix(route, "/")
		if route == "" {
			route = "/"
		}
		if strings.HasPrefix(route, "/dev/oidc") {
			return nil // development issuer: documented in ADR-0011, not part of the API contract
		}
		key := method + " " + route
		if seen[key] {
			return nil
		}
		seen[key] = true
		if !strings.Contains(string(spec), "\n  "+route+":\n") {
			missing = append(missing, key)
			return nil
		}
		// The method must appear under the path block.
		idx := strings.Index(string(spec), "\n  "+route+":\n")
		rest := string(spec)[idx+len(route)+5:]
		if next := strings.Index(rest, "\n  /"); next >= 0 {
			rest = rest[:next]
		}
		if !strings.Contains("\n"+rest, "\n    "+strings.ToLower(method)+":") {
			missing = append(missing, key+" (method)")
		}
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	sort.Strings(missing)
	for _, m := range missing {
		t.Errorf("undocumented: %s", m)
	}
}
