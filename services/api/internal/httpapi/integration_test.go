package httpapi

// Integration tests against a real PostgreSQL/PostGIS database. They run only when
// TEST_DATABASE_URL is set, e.g.
//
//	TEST_DATABASE_URL='postgres://reefchronicle:reefchronicle-dev-only@localhost:5432/reefchronicle_test?sslmode=disable' go test -race ./internal/httpapi/
//
// The database named in the URL is created if missing and its public schema is reset, so
// migrations are always exercised from empty. Never point this at a database you care about.

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/config"
	"reefchronicle/services/api/internal/modules/taxonomy"
	"reefchronicle/services/api/internal/modules/users"
	"reefchronicle/services/api/internal/platform/migrate"
	"reefchronicle/services/api/internal/platform/oidc"
	"reefchronicle/services/api/internal/platform/postgres"
	"reefchronicle/services/api/internal/platform/s3"
	"reefchronicle/services/api/migrations"
)

type env struct {
	t      *testing.T
	srv    *httptest.Server
	pool   *pgxpool.Pool
	issuer *oidc.Issuer
	tokens map[string]string
}

func setup(t *testing.T) *env {
	t.Helper()
	dsn := os.Getenv("TEST_DATABASE_URL")
	if dsn == "" {
		t.Skip("TEST_DATABASE_URL not set; skipping integration tests")
	}
	ctx := context.Background()
	ensureDatabase(t, dsn)
	pool, err := postgres.NewPool(ctx, dsn)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(pool.Close)
	if _, err := pool.Exec(ctx, `DROP SCHEMA public CASCADE; CREATE SCHEMA public`); err != nil {
		t.Fatal(err)
	}
	applied, err := migrate.Up(ctx, pool, migrations.FS)
	if err != nil {
		t.Fatalf("migrate from empty: %v", err)
	}
	if len(applied) == 0 || !applied[0].New {
		t.Fatalf("expected fresh migrations, got %+v", applied)
	}
	// Running again is a no-op.
	if again, err := migrate.Up(ctx, pool, migrations.FS); err != nil || again[0].New {
		t.Fatalf("second migrate run must be idempotent: %v %+v", err, again)
	}

	cfg, _ := config.Load(func(k string) string {
		return map[string]string{"TAXONOMY_PROVIDERS_ENABLED": "false", "RATE_LIMIT_PER_SECOND": "1000", "RATE_LIMIT_BURST": "1000"}[k]
	})
	issuer, err := oidc.New(oidc.Options{Issuer: "http://test.local/dev/oidc", Audience: cfg.Auth.Audience})
	if err != nil {
		t.Fatal(err)
	}
	verifier := auth.NewVerifier(cfg.Auth.Audience)
	verifier.AddIssuer(issuer.IssuerURL(), auth.StaticKeys{Set: issuer.PublicKeys()})
	deps := Deps{
		Logger: slog.New(slog.NewTextHandler(io.Discard, nil)), Version: "test", Config: cfg,
		DB: pool, DBPinger: pool, Verifier: verifier, Resolver: &users.Resolver{DB: pool}, DevIssuer: issuer,
		Taxonomy: &taxonomy.Service{DB: pool, CacheTTL: time.Hour},
	}
	if store, err := s3.New(s3.Config{Endpoint: cfg.Storage.Endpoint, Region: cfg.Storage.Region, Bucket: cfg.Storage.Bucket,
		AccessKeyID: cfg.Storage.AccessKeyID, SecretKey: cfg.Storage.SecretKey, ForcePathStyle: true}); err == nil {
		deps.Storage = store
		deps.StorePing = store
	}
	srv := httptest.NewServer(NewRouter(deps))
	t.Cleanup(srv.Close)
	e := &env{t: t, srv: srv, pool: pool, issuer: issuer, tokens: map[string]string{}}
	for _, u := range oidc.DefaultDevUsers {
		tok, err := issuer.MintAccessToken(u.Subject, time.Hour)
		if err != nil {
			t.Fatal(err)
		}
		e.tokens[u.Subject] = tok
	}
	return e
}

func ensureDatabase(t *testing.T, dsn string) {
	t.Helper()
	u, err := url.Parse(dsn)
	if err != nil {
		t.Fatal(err)
	}
	dbName := strings.TrimPrefix(u.Path, "/")
	if dbName == "" || dbName == "reefchronicle" || dbName == "postgres" {
		t.Fatalf("TEST_DATABASE_URL must name a dedicated test database, got %q", dbName)
	}
	admin := *u
	admin.Path = "/postgres"
	conn, err := pgx.Connect(context.Background(), admin.String())
	if err != nil {
		t.Fatalf("connect admin db: %v", err)
	}
	defer conn.Close(context.Background())
	var exists bool
	_ = conn.QueryRow(context.Background(), `SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)`, dbName).Scan(&exists)
	if !exists {
		if _, err := conn.Exec(context.Background(), fmt.Sprintf(`CREATE DATABASE %s`, pgx.Identifier{dbName}.Sanitize())); err != nil {
			t.Fatal(err)
		}
	}
}

type res struct {
	code int
	body map[string]any
	raw  []byte
}

func (e *env) do(method, path, who string, payload any, headers ...string) res {
	e.t.Helper()
	var body io.Reader
	if payload != nil {
		raw, _ := json.Marshal(payload)
		body = bytes.NewReader(raw)
	}
	req, _ := http.NewRequest(method, e.srv.URL+path, body)
	if payload != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	if who != "" {
		req.Header.Set("Authorization", "Bearer "+e.tokens[who])
	}
	for i := 0; i+1 < len(headers); i += 2 {
		req.Header.Set(headers[i], headers[i+1])
	}
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		e.t.Fatal(err)
	}
	defer resp.Body.Close()
	raw, _ := io.ReadAll(resp.Body)
	out := res{code: resp.StatusCode, raw: raw}
	_ = json.Unmarshal(raw, &out.body)
	return out
}

func (e *env) must(r res, code int, what string) map[string]any {
	e.t.Helper()
	if r.code != code {
		e.t.Fatalf("%s: got %d want %d: %s", what, r.code, code, r.raw)
	}
	return r.body
}

func str(m map[string]any, k string) string { v, _ := m[k].(string); return v }
func num(m map[string]any, k string) int    { v, _ := m[k].(float64); return int(v) }

// fixture creates an organization with members, a project, a site and a sensitive plot.
type fixture struct {
	org, project, site, plot string
	adminUID, diverUID       string
}

func (e *env) fixture() fixture {
	e.t.Helper()
	admin := e.must(e.do(http.MethodGet, "/me", "dev-org-admin", nil), 200, "me admin")
	diver := e.must(e.do(http.MethodGet, "/me", "dev-diver", nil), 200, "me diver")
	e.must(e.do(http.MethodGet, "/me", "dev-researcher", nil), 200, "me researcher")
	e.must(e.do(http.MethodGet, "/me", "dev-reviewer", nil), 200, "me reviewer")
	e.must(e.do(http.MethodGet, "/me", "dev-diver-2", nil), 200, "me diver2")
	researcher := e.must(e.do(http.MethodGet, "/me", "dev-researcher", nil), 200, "me researcher")

	org := e.must(e.do(http.MethodPost, "/organizations", "dev-org-admin", map[string]any{
		"slug": "reef-guardians", "name": "Reef Guardians", "kind": "CONSERVATION_ORG"}), 201, "create org")
	orgID := str(org, "id")
	e.must(e.do(http.MethodPost, "/organizations/"+orgID+"/members", "dev-org-admin", map[string]any{"user_id": str(researcher, "id"), "role": "RESEARCHER"}), 201, "add researcher")
	e.must(e.do(http.MethodPost, "/organizations/"+orgID+"/members", "dev-org-admin", map[string]any{"user_id": str(diver, "id"), "role": "MEMBER"}), 201, "add diver as member")

	proj := e.must(e.do(http.MethodPost, "/projects", "dev-org-admin", map[string]any{"org_id": orgID, "slug": "coral-watch", "name": "Coral Watch", "visibility": "PUBLIC", "accepts_contributions": true}), 201, "create project")
	site := e.must(e.do(http.MethodPost, "/sites", "dev-org-admin", map[string]any{"org_id": orgID, "name": "Crystal Bay", "latitude": -8.71402, "longitude": 115.45801,
		"visibility": "PUBLIC_APPROXIMATE_LOCATION"}), 201, "create site")
	plot := e.must(e.do(http.MethodPost, "/plots", "dev-org-admin", map[string]any{"project_id": str(proj, "id"), "site_id": str(site, "id"), "code": "P01", "name": "North table",
		"latitude": -8.71402, "longitude": 115.45801, "radius_m": 25, "landmarks": []map[string]string{{"id": "L1", "name": "Mooring block"}}}), 201, "create plot")
	return fixture{org: orgID, project: str(proj, "id"), site: str(site, "id"), plot: str(plot, "id"), adminUID: str(admin, "id"), diverUID: str(diver, "id")}
}

func TestIntegrationPermissionsAndLocations(t *testing.T) {
	e := setup(t)
	f := e.fixture()

	// Private dive: owner yes, stranger/anonymous 404, org members no (dives are personal).
	dive := e.must(e.do(http.MethodPost, "/dives", "dev-diver", map[string]any{"started_at": "2026-07-09T01:50:00Z", "timezone": "Asia/Makassar",
		"surface_latitude": -8.7143, "surface_longitude": 115.4579, "site_id": f.site}), 201, "create dive")
	diveID := str(dive, "id")
	e.must(e.do(http.MethodGet, "/dives/"+diveID, "dev-diver", nil), 200, "owner reads dive")
	e.must(e.do(http.MethodGet, "/dives/"+diveID, "dev-diver-2", nil), 404, "stranger cannot read private dive")
	e.must(e.do(http.MethodGet, "/dives/"+diveID, "", nil), 404, "anonymous cannot read private dive")
	e.must(e.do(http.MethodGet, "/dives/"+diveID, "dev-org-admin", nil), 404, "org admin cannot read a member's private dive")
	e.must(e.do(http.MethodPatch, "/dives/"+diveID, "dev-diver-2", map[string]any{"notes": "hacked", "version": 1}), 404, "stranger cannot edit")

	// Public with approximate location: everyone reads, coordinates rounded, owner exact.
	e.must(e.do(http.MethodPatch, "/dives/"+diveID, "dev-diver", map[string]any{"visibility": "PUBLIC_APPROXIMATE_LOCATION", "version": 1}), 200, "publish approx")
	pub := e.must(e.do(http.MethodGet, "/dives/"+diveID, "", nil), 200, "anonymous reads public dive")
	if pub["surface_latitude"].(float64) == -8.7143 || pub["location_precision"] != "APPROXIMATE" {
		t.Errorf("public viewer must get generalized coordinates: %v %v", pub["surface_latitude"], pub["location_precision"])
	}
	own := e.must(e.do(http.MethodGet, "/dives/"+diveID, "dev-diver", nil), 200, "owner reads")
	if own["surface_latitude"].(float64) != -8.7143 || own["location_precision"] != "FULL" {
		t.Errorf("owner must get exact coordinates: %v", own)
	}
	// Lists apply the same filter.
	anonList := e.must(e.do(http.MethodGet, "/dives", "", nil), 200, "anonymous list")
	if len(anonList["items"].([]any)) != 1 {
		t.Errorf("anonymous list should contain the public dive only: %s", anonList)
	}
	strangerPrivateList := e.must(e.do(http.MethodGet, "/dives?owner_user_id="+f.diverUID, "dev-diver-2", nil), 200, "stranger list")
	for _, it := range strangerPrivateList["items"].([]any) {
		if it.(map[string]any)["visibility"] == "PRIVATE" {
			t.Error("private dives leaked into a stranger's list")
		}
	}

	// Sensitive plot: researcher sees coordinates and landmarks; member, stranger, anonymous do not.
	rp := e.must(e.do(http.MethodGet, "/plots/"+f.plot, "dev-researcher", nil), 200, "researcher reads plot")
	if rp["latitude"] == nil || rp["location_precision"] != "FULL" || len(rp["landmarks"].([]any)) != 1 {
		t.Errorf("researcher must see full plot detail: %s", rp)
	}
	e.must(e.do(http.MethodGet, "/plots/"+f.plot, "dev-diver", nil), 404, "ordinary member cannot read RESEARCH_ONLY plot")
	e.must(e.do(http.MethodGet, "/plots/"+f.plot, "dev-diver-2", nil), 404, "stranger cannot read plot")
	e.must(e.do(http.MethodGet, "/plots/"+f.plot, "", nil), 404, "anonymous cannot read plot")
	// Even if an admin makes the plot public, its coordinates stay hidden from outsiders.
	e.must(e.do(http.MethodPatch, "/plots/"+f.plot, "dev-org-admin", map[string]any{"visibility": "PUBLIC", "version": 1}), 200, "publish plot")
	pp := e.must(e.do(http.MethodGet, "/plots/"+f.plot, "", nil), 200, "anonymous reads public plot")
	if pp["latitude"] != nil || pp["longitude"] != nil || pp["location_precision"] != "NONE" || len(pp["landmarks"].([]any)) != 0 {
		t.Errorf("sensitive plot coordinates leaked to anonymous viewer: %s", jsonOf(pp))
	}
	// Site with approximate visibility rounds for strangers.
	site := e.must(e.do(http.MethodGet, "/sites/"+f.site, "dev-diver-2", nil), 200, "stranger reads site")
	if site["latitude"].(float64) == -8.71402 || site["location_precision"] != "APPROXIMATE" {
		t.Errorf("site must be generalized for strangers: %v", site["latitude"])
	}
	// Writes by non-admin members on organization records are refused.
	e.must(e.do(http.MethodPatch, "/projects/"+f.project, "dev-diver", map[string]any{"name": "x", "version": 1}), 403, "member cannot edit project")
	e.must(e.do(http.MethodPost, "/plots", "dev-diver-2", map[string]any{"project_id": f.project, "site_id": f.site, "code": "P09", "name": "x"}), 403, "stranger cannot create plot")
	// Unauthenticated writes and bad tokens.
	e.must(e.do(http.MethodPost, "/dives", "", map[string]any{"started_at": "2026-07-09T01:50:00Z"}), 401, "anonymous create")
	bad := e.do(http.MethodGet, "/me", "", nil, "Authorization", "Bearer not-a-token")
	if bad.code != 401 {
		t.Errorf("garbage token: %d", bad.code)
	}
	// Validation problems.
	v := e.do(http.MethodPost, "/dives", "dev-diver", map[string]any{"started_at": "2026-07-09T01:50:00Z", "timezone": "Mars/Olympus", "max_depth_m": 999})
	if v.code != 400 || len(v.body["errors"].([]any)) < 2 {
		t.Errorf("validation: %d %s", v.code, v.raw)
	}
	// Optimistic concurrency.
	c := e.do(http.MethodPatch, "/dives/"+diveID, "dev-diver", map[string]any{"notes": "stale", "version": 1})
	if c.code != 409 || c.body["current"] == nil {
		t.Errorf("stale version must 409 with current: %d %s", c.code, c.raw)
	}
	// Provenance recorded and readable by the owner, hidden from strangers.
	ev := e.must(e.do(http.MethodGet, "/provenance/dive/"+diveID+"/events", "dev-diver", nil), 200, "provenance")
	if len(ev["items"].([]any)) < 2 {
		t.Errorf("expected CREATED and EDITED events: %s", ev)
	}
}

func jsonOf(m map[string]any) string { b, _ := json.Marshal(m); return string(b) }

func TestIntegrationSyncIdempotencyConflictsAndCodes(t *testing.T) {
	e := setup(t)
	f := e.fixture()
	diveID := "0193a5ee-1111-7000-8000-000000000001"
	change := func(cid string, base int, notes string) map[string]any {
		return map[string]any{"change_id": cid, "entity_type": "dive", "entity_id": diveID, "operation": "UPSERT", "base_version": base,
			"payload": map[string]any{"started_at": "2026-07-09T01:50:00Z", "timezone": "UTC", "notes": notes}}
	}
	cid1 := "0193a5ee-2222-7000-8000-000000000001"
	r := e.must(e.do(http.MethodPost, "/sync/push", "dev-diver", map[string]any{"changes": []any{change(cid1, 0, "first")}}), 200, "push create")
	results := r["results"].([]any)
	if results[0].(map[string]any)["status"] != "applied" || num(results[0].(map[string]any), "version") != 1 {
		t.Fatalf("create: %v", results[0])
	}
	// Replaying the same change id is a no-op that still reports applied/version 1.
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-diver", map[string]any{"changes": []any{change(cid1, 0, "first")}}), 200, "replay")
	if rr := r["results"].([]any)[0].(map[string]any); rr["status"] != "applied" || num(rr, "version") != 1 {
		t.Fatalf("replay must be idempotent: %v", rr)
	}
	var n int
	_ = e.pool.QueryRow(context.Background(), `SELECT count(*) FROM sync_changes WHERE entity_id = $1`, diveID).Scan(&n)
	if n != 1 {
		t.Errorf("replay must not append a second change, got %d", n)
	}
	// Stale base version → conflict with current record.
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-diver", map[string]any{"changes": []any{
		change("0193a5ee-2222-7000-8000-000000000002", 1, "second"),
		change("0193a5ee-2222-7000-8000-000000000003", 1, "stale"),
	}}), 200, "push update + stale")
	results = r["results"].([]any)
	if results[0].(map[string]any)["status"] != "applied" || num(results[0].(map[string]any), "version") != 2 {
		t.Errorf("update: %v", results[0])
	}
	if cf := results[1].(map[string]any); cf["status"] != "conflict" || cf["current"] == nil || num(cf, "version") != 2 {
		t.Errorf("stale change must conflict with current: %v", cf)
	}
	// Another user cannot touch the record.
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-diver-2", map[string]any{"changes": []any{change("0193a5ee-2222-7000-8000-000000000004", 2, "hijack")}}), 200, "push by stranger")
	if rr := r["results"].([]any)[0].(map[string]any); rr["status"] != "rejected" {
		t.Errorf("stranger push must be rejected: %v", rr)
	}
	// Unknown entity type is rejected per item.
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-diver", map[string]any{"changes": []any{map[string]any{"change_id": "0193a5ee-2222-7000-8000-000000000005",
		"entity_type": "spaceship", "entity_id": diveID, "operation": "UPSERT", "base_version": 0, "payload": map[string]any{}}}}), 200, "unknown type")
	if rr := r["results"].([]any)[0].(map[string]any); rr["status"] != "rejected" {
		t.Errorf("unknown type: %v", rr)
	}

	// Entity codes are unique per project: the second COR-0001 conflicts.
	ent := map[string]any{"change_id": "0193a5ee-2222-7000-8000-000000000006", "entity_type": "persistent_reef_entity", "entity_id": "0193a5ee-3333-7000-8000-000000000001",
		"operation": "UPSERT", "base_version": 0, "payload": map[string]any{"project_id": f.project, "plot_id": f.plot, "code": "COR-0001", "kind": "CORAL_COLONY"}}
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-researcher", map[string]any{"changes": []any{ent}}), 200, "push entity")
	if rr := r["results"].([]any)[0].(map[string]any); rr["status"] != "applied" {
		t.Fatalf("entity push: %v", rr)
	}
	dup := map[string]any{"change_id": "0193a5ee-2222-7000-8000-000000000007", "entity_type": "persistent_reef_entity", "entity_id": "0193a5ee-3333-7000-8000-000000000002",
		"operation": "UPSERT", "base_version": 0, "payload": map[string]any{"project_id": f.project, "code": "COR-0001", "kind": "CORAL_COLONY"}}
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-researcher", map[string]any{"changes": []any{dup}}), 200, "push duplicate code")
	if rr := r["results"].([]any)[0].(map[string]any); rr["status"] != "conflict" {
		t.Errorf("duplicate code must conflict: %v", rr)
	}
	// REST create without a code allocates the next one.
	next := e.must(e.do(http.MethodPost, "/reef-entities", "dev-researcher", map[string]any{"project_id": f.project, "kind": "CORAL_COLONY"}), 201, "auto code")
	if next["code"] != "COR-0002" {
		t.Errorf("expected COR-0002, got %v", next["code"])
	}

	// Pull: the diver sees own dive changes; the stranger does not; the researcher sees entities.
	pull := e.must(e.do(http.MethodGet, "/sync/pull?cursor=0", "dev-diver", nil), 200, "pull diver")
	var sawDive bool
	for _, c := range pull["changes"].([]any) {
		if c.(map[string]any)["entity_id"] == diveID {
			sawDive = true
		}
	}
	if !sawDive {
		t.Error("owner must pull own dive changes")
	}
	pull2 := e.must(e.do(http.MethodGet, "/sync/pull?cursor=0", "dev-diver-2", nil), 200, "pull stranger")
	for _, c := range pull2["changes"].([]any) {
		cm := c.(map[string]any)
		if cm["entity_id"] == diveID || cm["entity_type"] == "persistent_reef_entity" || cm["entity_type"] == "monitoring_plot" {
			t.Errorf("stranger pulled a private/research record: %v", cm["entity_type"])
		}
	}
	pull3 := e.must(e.do(http.MethodGet, "/sync/pull?cursor=0&entity_type=persistent_reef_entity", "dev-researcher", nil), 200, "pull researcher")
	if len(pull3["changes"].([]any)) < 2 {
		t.Errorf("researcher must pull entity changes: %s", pull3)
	}
	// Cursor advances and paging terminates.
	paged := e.must(e.do(http.MethodGet, "/sync/pull?cursor=0&limit=1", "dev-diver", nil), 200, "pull paged")
	if paged["has_more"] != true || len(paged["changes"].([]any)) != 1 {
		t.Errorf("paging: %s", paged)
	}
	// Append-only pushes: a review never conflicts even when replayed with a different base.
	rev := map[string]any{"change_id": "0193a5ee-2222-7000-8000-000000000008", "entity_type": "review", "entity_id": "0193a5ee-4444-7000-8000-000000000001",
		"operation": "UPSERT", "base_version": 7, "payload": map[string]any{"subject_type": "dive", "subject_id": diveID, "from_state": "AI_UNVERIFIED", "to_state": "USER_CONFIRMED"}}
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-diver", map[string]any{"changes": []any{rev}}), 200, "push review")
	if rr := r["results"].([]any)[0].(map[string]any); rr["status"] != "applied" {
		t.Errorf("review push: %v", rr)
	}
	// A plain diver cannot push an expert verification.
	exp := map[string]any{"change_id": "0193a5ee-2222-7000-8000-000000000009", "entity_type": "review", "entity_id": "0193a5ee-4444-7000-8000-000000000002",
		"operation": "UPSERT", "base_version": 0, "payload": map[string]any{"subject_type": "dive", "subject_id": diveID, "from_state": "AI_UNVERIFIED", "to_state": "EXPERT_VERIFIED"}}
	r = e.must(e.do(http.MethodPost, "/sync/push", "dev-diver-2", map[string]any{"changes": []any{exp}}), 200, "push expert review")
	if rr := r["results"].([]any)[0].(map[string]any); rr["status"] != "rejected" {
		t.Errorf("non-reviewer expert verification must be rejected: %v", rr)
	}
}

func TestIntegrationReefWorkflowAndReviews(t *testing.T) {
	e := setup(t)
	f := e.fixture()
	ent := e.must(e.do(http.MethodPost, "/reef-entities", "dev-researcher", map[string]any{"project_id": f.project, "plot_id": f.plot, "kind": "RESTORATION_COLONY", "name": "Fragment 3"}), 201, "entity")
	survey := e.must(e.do(http.MethodPost, "/surveys", "dev-researcher", map[string]any{"project_id": f.project, "plot_id": f.plot, "surveyed_at": "2026-07-09T02:00:00Z"}), 201, "survey")
	obs := e.must(e.do(http.MethodPost, "/observations", "dev-researcher", map[string]any{"survey_id": str(survey, "id"), "plot_id": f.plot, "observed_at": "2026-07-09T02:10:00Z",
		"condition": map[string]any{"possible_bleaching": map[string]any{"flag": true, "note": "pale tips"}}}), 201, "observation")
	if obs["org_id"] != f.org || obs["project_id"] != f.project {
		t.Errorf("observation must inherit org/project from plot: %s", obs)
	}
	badCond := e.do(http.MethodPost, "/observations", "dev-researcher", map[string]any{"plot_id": f.plot, "observed_at": "2026-07-09T02:10:00Z", "condition": map[string]any{"growth_cm": 3}})
	if badCond.code != 400 {
		t.Errorf("quantitative condition keys must be rejected: %d", badCond.code)
	}
	mp := e.must(e.do(http.MethodPost, "/match-proposals", "dev-researcher", map[string]any{"observation_id": str(obs, "id"), "candidate_entity_id": str(ent, "id"), "overall_score": 82,
		"components": map[string]any{"visual": 0.89, "plot": 1.0}}), 201, "proposal")
	if mp["status"] != "UNVERIFIED" {
		t.Errorf("proposals start UNVERIFIED: %v", mp["status"])
	}
	// Strangers and ordinary members cannot see or decide research-only proposals.
	e.must(e.do(http.MethodGet, "/match-proposals/"+str(mp, "id"), "dev-diver", nil), 404, "member cannot see proposal")
	e.must(e.do(http.MethodPost, "/match-proposals/"+str(mp, "id")+"/decision", "dev-diver-2", map[string]any{"decision": "CONFIRM"}), 404, "stranger cannot decide")
	// Reviewer (added below) confirms → observation linked, verification raised.
	reviewer := e.must(e.do(http.MethodGet, "/me", "dev-reviewer", nil), 200, "me reviewer")
	e.must(e.do(http.MethodPost, "/organizations/"+f.org+"/members", "dev-org-admin", map[string]any{"user_id": str(reviewer, "id"), "role": "REVIEWER"}), 201, "add reviewer")
	dec := e.must(e.do(http.MethodPost, "/match-proposals/"+str(mp, "id")+"/decision", "dev-reviewer", map[string]any{"decision": "CONFIRM", "rationale": "Same branching pattern and position"}), 200, "confirm")
	if dec["status"] != "CONFIRMED" {
		t.Errorf("confirm: %s", dec)
	}
	linked := e.must(e.do(http.MethodGet, "/observations/"+str(obs, "id"), "dev-researcher", nil), 200, "observation after confirm")
	if linked["entity_id"] != str(ent, "id") || linked["verification_state"] != "EXPERT_VERIFIED" {
		t.Errorf("confirm must link entity and raise verification: %s", linked)
	}
	hist := e.must(e.do(http.MethodGet, "/reef-entities/"+str(ent, "id")+"/history", "dev-researcher", nil), 200, "history")
	if len(hist["observations"].([]any)) != 1 || hist["coverage"].(map[string]any)["observation_count"].(float64) != 1 {
		t.Errorf("history: %s", hist)
	}
	// Review transitions: owner may reject, cannot expert-verify; reviewer may.
	enc := e.must(e.do(http.MethodPost, "/encounters", "dev-diver", map[string]any{"dive_id": mustDive(e), "kind": "ANIMAL_SIGHTING", "category": "turtle", "start_s": 512.3, "end_s": 548.9}), 201, "encounter")
	e.must(e.do(http.MethodPost, "/encounters/"+str(enc, "id")+"/reviews", "dev-diver", map[string]any{"to_state": "EXPERT_VERIFIED"}), 403, "owner cannot expert-verify")
	e.must(e.do(http.MethodPost, "/encounters/"+str(enc, "id")+"/reviews", "dev-diver", map[string]any{"to_state": "USER_CONFIRMED"}), 201, "owner confirms")
	ident := e.must(e.do(http.MethodPost, "/identifications", "dev-diver", map[string]any{"subject_type": "ENCOUNTER", "subject_id": str(enc, "id"), "display_name": "Chelonia mydas",
		"source": "AI", "ranks": map[string]any{"species": map[string]any{"name": "Chelonia mydas", "confidence": 0.81}}}), 201, "identification")
	e.must(e.do(http.MethodPost, "/identifications", "dev-diver", map[string]any{"subject_type": "ENCOUNTER", "subject_id": str(enc, "id"), "display_name": "x", "source": "AI", "verification_state": "EXPERT_VERIFIED"}), 400, "AI ident cannot start verified")
	e.must(e.do(http.MethodPut, "/me/bucket-list/"+str(ident, "id"), "dev-diver", map[string]any{"label": "x", "version": 1}), 404, "wrong resource id")
	// Passport aggregates the confirmed encounter.
	e.must(e.do(http.MethodPost, "/encounters/"+str(enc, "id")+"/passport", "dev-diver", nil), 200, "add to passport")
	pass := e.must(e.do(http.MethodGet, "/me/passport", "dev-diver", nil), 200, "passport")
	if num(pass, "taxa") != 1 || pass["items"].([]any)[0].(map[string]any)["display_name"] != "Chelonia mydas" {
		t.Errorf("passport: %s", pass)
	}
}

func mustDive(e *env) string {
	d := e.must(e.do(http.MethodPost, "/dives", "dev-diver", map[string]any{"started_at": "2026-07-09T01:50:00Z", "timezone": "UTC"}), 201, "dive for encounter")
	return str(d, "id")
}

func TestIntegrationMediaUploadConsent(t *testing.T) {
	e := setup(t)
	asset := e.must(e.do(http.MethodPost, "/media-assets", "dev-diver", map[string]any{"kind": "VIDEO", "sha256": strings.Repeat("ab", 32), "file_name": "GX010142.MP4"}), 201, "asset")
	id := str(asset, "id")
	// Object keys from clients are ignored.
	if asset["original_key"] != nil {
		t.Error("clients must not set object keys")
	}
	noConsent := e.do(http.MethodPost, "/media-assets/"+id+"/uploads", "dev-diver", map[string]any{"derivative": "THUMBNAIL", "content_type": "image/jpeg", "size_bytes": 1000, "consent": false})
	if noConsent.code != 400 {
		t.Errorf("upload without consent must be rejected: %d %s", noConsent.code, noConsent.raw)
	}
	origNoFlag := e.do(http.MethodPost, "/media-assets/"+id+"/uploads", "dev-diver", map[string]any{"derivative": "ORIGINAL", "content_type": "video/mp4", "size_bytes": 1000, "consent": true})
	if origNoFlag.code != 400 {
		t.Errorf("original without consent_original must be rejected: %d", origNoFlag.code)
	}
	stranger := e.do(http.MethodPost, "/media-assets/"+id+"/uploads", "dev-diver-2", map[string]any{"derivative": "THUMBNAIL", "content_type": "image/jpeg", "size_bytes": 1000, "consent": true})
	if stranger.code != 404 {
		t.Errorf("strangers cannot request uploads: %d", stranger.code)
	}
	ok := e.do(http.MethodPost, "/media-assets/"+id+"/uploads", "dev-diver", map[string]any{"derivative": "THUMBNAIL", "content_type": "image/jpeg", "size_bytes": 11, "consent": true})
	switch ok.code {
	case 201:
		ticket := ok.body
		uploadURL := str(ticket, "upload_url")
		if !strings.Contains(uploadURL, "X-Amz-Signature") {
			t.Fatalf("expected a pre-signed URL: %s", uploadURL)
		}
		req, _ := http.NewRequest(http.MethodPut, uploadURL, strings.NewReader("hello-world"))
		req.Header.Set("Content-Type", "image/jpeg")
		req.ContentLength = 11
		resp, err := http.DefaultClient.Do(req)
		if err != nil {
			t.Fatalf("put to object storage: %v", err)
		}
		resp.Body.Close()
		if resp.StatusCode/100 != 2 {
			t.Fatalf("object storage PUT: %d", resp.StatusCode)
		}
		uid := str(ticket["upload"].(map[string]any), "id")
		done := e.must(e.do(http.MethodPost, "/media-assets/"+id+"/uploads/"+uid+"/complete", "dev-diver", nil), 200, "complete")
		if done["uploaded_at"] == nil {
			t.Errorf("complete: %s", done)
		}
		url := e.must(e.do(http.MethodGet, "/media-assets/"+id+"/derivatives/THUMBNAIL/url", "dev-diver", nil), 200, "signed get")
		if !strings.Contains(str(url, "url"), "X-Amz-Signature") {
			t.Errorf("signed get: %s", url)
		}
		e.must(e.do(http.MethodGet, "/media-assets/"+id+"/derivatives/THUMBNAIL/url", "dev-diver-2", nil), 404, "private asset hidden from strangers")
		e.must(e.do(http.MethodGet, "/media-assets/"+id+"/derivatives/ORIGINAL/url", "dev-diver", nil), 404, "no original uploaded")
	case 502:
		t.Log("object storage not reachable; presign path skipped (consent checks verified)")
	default:
		t.Fatalf("upload ticket: %d %s", ok.code, ok.raw)
	}
}

func TestIntegrationContributionsAndImpact(t *testing.T) {
	e := setup(t)
	f := e.fixture()
	dive := e.must(e.do(http.MethodPost, "/dives", "dev-diver", map[string]any{"started_at": "2026-07-09T01:50:00Z", "timezone": "UTC", "site_id": f.site,
		"surface_latitude": -8.7141, "surface_longitude": 115.4581}), 201, "dive")
	offers := e.must(e.do(http.MethodGet, "/dives/"+str(dive, "id")+"/contribution-offers", "dev-diver", nil), 200, "offers")
	items := offers["items"].([]any)
	if len(items) != 1 || items[0].(map[string]any)["plot_code"] != "P01" || !strings.Contains(str(items[0].(map[string]any), "message"), "P01") {
		t.Fatalf("offers: %s", offers)
	}
	if _, leaked := items[0].(map[string]any)["latitude"]; leaked {
		t.Error("offers must not expose plot coordinates")
	}
	e.must(e.do(http.MethodGet, "/dives/"+str(dive, "id")+"/contribution-offers", "dev-diver-2", nil), 404, "offers are owner-only")
	c := e.must(e.do(http.MethodPost, "/contributions", "dev-diver", map[string]any{"dive_id": str(dive, "id"), "project_id": f.project, "plot_id": f.plot}), 201, "offer")
	if c["status"] != "OFFERED" {
		t.Errorf("status: %v", c["status"])
	}
	impact := e.must(e.do(http.MethodGet, "/me/impact", "dev-diver", nil), 200, "impact before consent")
	if num(impact, "contributed_dives") != 0 {
		t.Errorf("no consent → no impact: %s", impact)
	}
	e.must(e.do(http.MethodPost, "/contributions/"+str(c, "id")+"/consent", "dev-diver-2", map[string]any{"consent": true}), 404, "only the diver consents")
	e.must(e.do(http.MethodPost, "/contributions/"+str(c, "id")+"/consent", "dev-diver", map[string]any{"consent": true}), 200, "consent")
	impact = e.must(e.do(http.MethodGet, "/me/impact", "dev-diver", nil), 200, "impact after consent")
	if num(impact, "contributed_dives") != 1 {
		t.Errorf("impact: %s", impact)
	}
	// Reviewer may move the review state but cannot grant consent on the diver's behalf.
	reviewer := e.must(e.do(http.MethodGet, "/me", "dev-reviewer", nil), 200, "me reviewer")
	e.must(e.do(http.MethodPost, "/organizations/"+f.org+"/members", "dev-org-admin", map[string]any{"user_id": str(reviewer, "id"), "role": "REVIEWER"}), 201, "add reviewer")
	upd := e.must(e.do(http.MethodPatch, "/contributions/"+str(c, "id"), "dev-reviewer", map[string]any{"status": "USED", "usage_note": "Included in the 2026 plot report", "version": 2}), 200, "mark used")
	if upd["status"] != "USED" {
		t.Errorf("used: %s", upd)
	}
	proj := e.must(e.do(http.MethodGet, "/projects/"+f.project+"/impact", "", nil), 200, "project impact (public project)")
	if num(proj, "contributed_dives") != 1 || num(proj, "contributors") != 1 {
		t.Errorf("project impact: %s", proj)
	}
}

func TestIntegrationOrgReviewOfSyncedRecords(t *testing.T) {
	e := setup(t)
	f := e.fixture()
	reviewer := e.must(e.do(http.MethodGet, "/me", "dev-reviewer", nil), 200, "me reviewer")
	e.must(e.do(http.MethodPost, "/organizations/"+f.org+"/members", "dev-org-admin", map[string]any{"user_id": str(reviewer, "id"), "role": "REVIEWER"}), 201, "add reviewer")

	diveID, mediaID, encID, identID := "0193a5ee-5555-7000-8000-000000000001", "0193a5ee-5555-7000-8000-000000000002",
		"0193a5ee-5555-7000-8000-000000000003", "0193a5ee-5555-7000-8000-000000000004"
	push := func(who string, changes ...map[string]any) []any {
		list := make([]any, len(changes))
		for i, c := range changes {
			list[i] = c
		}
		return e.must(e.do(http.MethodPost, "/sync/push", who, map[string]any{"changes": list}), 200, "push")["results"].([]any)
	}
	ch := func(cid, ty, id string, payload map[string]any) map[string]any {
		return map[string]any{"change_id": cid, "entity_type": ty, "entity_id": id, "operation": "UPSERT", "base_version": 0, "payload": payload}
	}
	results := push("dev-diver",
		ch("0193a5ee-6666-7000-8000-000000000001", "dive", diveID, map[string]any{"started_at": "2026-08-01T01:00:00Z", "timezone": "UTC", "org_id": f.org, "visibility": "ORGANIZATION_ONLY"}),
		ch("0193a5ee-6666-7000-8000-000000000002", "media_asset", mediaID, map[string]any{"dive_id": diveID, "kind": "VIDEO", "sha256": strings.Repeat("ef", 32), "file_name": "a.mp4", "file_size_bytes": 1, "org_id": f.org, "visibility": "ORGANIZATION_ONLY"}),
		ch("0193a5ee-6666-7000-8000-000000000003", "encounter", encID, map[string]any{"dive_id": diveID, "media_asset_id": mediaID, "kind": "ANIMAL_SIGHTING", "category": "turtle", "start_s": 1, "end_s": 2, "org_id": f.org, "visibility": "ORGANIZATION_ONLY"}),
		ch("0193a5ee-6666-7000-8000-000000000004", "taxonomic_identification", identID, map[string]any{"subject_type": "ENCOUNTER", "subject_id": encID, "ranks": map[string]any{}, "display_name": "Chelonia sp.", "source": "AI", "org_id": f.org}),
	)
	for _, r := range results {
		if r.(map[string]any)["status"] != "applied" {
			t.Fatalf("push: %v", r)
		}
	}
	var cursor string
	if p := e.must(e.do(http.MethodGet, "/sync/pull?cursor=0&limit=1000", "dev-diver", nil), 200, "pull before"); true {
		cursor = str(p, "next_cursor")
	}

	// An organization reviewer may review records they cannot edit.
	e.must(e.do(http.MethodPost, "/encounters/"+encID+"/reviews", "dev-reviewer", map[string]any{"to_state": "COMMUNITY_REVIEWED", "rationale": "scutes"}), 201, "review encounter")
	e.must(e.do(http.MethodPost, "/identifications/"+identID+"/reviews", "dev-reviewer", map[string]any{"to_state": "COMMUNITY_REVIEWED"}), 201, "review identification")
	if r := e.do(http.MethodPatch, "/encounters/"+encID, "dev-reviewer", map[string]any{"notes": "edited", "version": 2}); r.code < 400 {
		t.Errorf("a reviewer must not edit the encounter itself: %d", r.code)
	}

	// The owner's change feed carries both reviews and the new states.
	pull := e.must(e.do(http.MethodGet, "/sync/pull?cursor="+cursor+"&limit=1000", "dev-diver", nil), 200, "pull after")
	seen := map[string]int{}
	for _, c := range pull["changes"].([]any) {
		cm := c.(map[string]any)
		seen[str(cm, "entity_type")]++
		if str(cm, "entity_type") == "encounter" && cm["payload"].(map[string]any)["verification_state"] != "COMMUNITY_REVIEWED" {
			t.Errorf("encounter change must carry the reviewed state: %v", cm["payload"])
		}
	}
	if seen["review"] != 2 || seen["encounter"] != 1 || seen["taxonomic_identification"] != 1 {
		t.Errorf("owner must receive reviews and updated states, got %v", seen)
	}

	// Attaching records to an organization requires membership.
	r := push("dev-diver-2", ch("0193a5ee-6666-7000-8000-000000000005", "dive", "0193a5ee-5555-7000-8000-000000000009",
		map[string]any{"started_at": "2026-08-02T01:00:00Z", "timezone": "UTC", "org_id": f.org}))
	if rr := r[0].(map[string]any); rr["status"] != "rejected" {
		t.Errorf("non-member org attachment must be rejected: %v", rr)
	}
}
