// Package httpapi wires HTTP routes, middleware and modules. Routes must match the OpenAPI
// contract in services/api/openapi.yaml (a test enforces it).
package httpapi

import (
	"context"
	"errors"
	"log/slog"
	"net/http"
	"strings"
	"sync"
	"time"

	"github.com/go-chi/chi/v5"
	"github.com/go-chi/chi/v5/middleware"
	"github.com/go-chi/cors"
	"golang.org/x/time/rate"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/config"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/httpx"
	"reefchronicle/services/api/internal/modules/analysis"
	"reefchronicle/services/api/internal/modules/contributions"
	"reefchronicle/services/api/internal/modules/dives"
	"reefchronicle/services/api/internal/modules/media"
	"reefchronicle/services/api/internal/modules/ops"
	"reefchronicle/services/api/internal/modules/orgs"
	"reefchronicle/services/api/internal/modules/projects"
	"reefchronicle/services/api/internal/modules/provenance"
	"reefchronicle/services/api/internal/modules/reef"
	syncmod "reefchronicle/services/api/internal/modules/sync"
	"reefchronicle/services/api/internal/modules/taxonomy"
	"reefchronicle/services/api/internal/modules/users"
	"reefchronicle/services/api/internal/platform/oidc"
	"reefchronicle/services/api/internal/platform/postgres"
)

// Resolver turns verified claims into a Principal (implemented by users.Resolver).
type Resolver interface {
	Resolve(ctx context.Context, c auth.Claims) (*auth.Principal, error)
}

// Deps are the router's dependencies. DB may be nil (then only probes and the dev issuer
// work, and data routes answer 503).
type Deps struct {
	Logger    *slog.Logger
	Version   string
	Config    config.Config
	DB        syncmod.Beginner // *pgxpool.Pool
	DBPinger  ops.Pinger
	Verifier  *auth.Verifier
	Resolver  Resolver
	DevIssuer *oidc.Issuer
	Storage   media.Signer
	StorePing ops.Pinger
	Taxonomy  *taxonomy.Service
}

// NewRouter builds the HTTP handler.
func NewRouter(deps Deps) http.Handler {
	r := chi.NewRouter()
	r.Use(middleware.RequestID)
	r.Use(middleware.RealIP)
	r.Use(requestLogger(deps.Logger))
	r.Use(middleware.Recoverer)
	r.Use(middleware.Timeout(60 * time.Second))
	r.Use(cors.Handler(cors.Options{
		AllowedOrigins:   deps.Config.CORSOrigins,
		AllowedMethods:   []string{http.MethodGet, http.MethodPost, http.MethodPut, http.MethodPatch, http.MethodDelete, http.MethodOptions},
		AllowedHeaders:   []string{"Accept", "Authorization", "Content-Type", "If-Match", "X-Request-Id"},
		ExposedHeaders:   []string{"X-Request-Id", "ETag"},
		AllowCredentials: false,
		MaxAge:           300,
	}))

	// Probes and the development issuer are reachable without authentication or a database.
	(&ops.Handler{Version: deps.Version, DB: deps.DBPinger, Storage: deps.StorePing, Logger: deps.Logger}).Routes(r)
	if deps.DevIssuer != nil {
		r.Mount("/dev/oidc", deps.DevIssuer.Routes())
	}

	r.Group(func(r chi.Router) {
		r.Use(authenticate(deps.Verifier, deps.Resolver, deps.Logger))
		r.Use(rateLimit(deps.Config.RateLimit))
		r.Use(requireDatabase(deps.DB))
		mountModules(r, deps)
	})
	return r
}

func mountModules(r chi.Router, deps Deps) {
	// When no database is configured the requireDatabase middleware answers 503 before any
	// module handler runs, so a nil Querier is never dereferenced.
	var db postgres.Querier
	if deps.DB != nil {
		db = deps.DB
	}
	(&users.Handler{DB: db}).Routes(r)
	(&orgs.Handler{DB: db}).Routes(r)
	(&projects.Handler{DB: db}).Routes(r)
	(&dives.Handler{DB: db}).Routes(r)
	(&media.Handler{DB: db, Signer: deps.Storage, TTL: deps.Config.Storage.URLTTL}).Routes(r)
	(&analysis.Handler{DB: db}).Routes(r)
	(&reef.Handler{DB: db}).Routes(r)
	(&contributions.Handler{DB: db}).Routes(r)
	(&provenance.Handler{DB: db, CanRead: canReadSubject(db)}).Routes(r)
	if deps.Taxonomy != nil {
		(&taxonomy.Handler{Service: deps.Taxonomy}).Routes(r)
	} else {
		(&taxonomy.Handler{Service: &taxonomy.Service{DB: db, CacheTTL: time.Hour}}).Routes(r)
	}
	if deps.DB != nil {
		(&syncmod.Handler{Service: &syncmod.Service{DB: deps.DB, Appliers: Appliers(db)}}).Routes(r)
	} else {
		(&syncmod.Handler{Service: &syncmod.Service{DB: nil, Appliers: map[string]syncmod.Applier{}}}).Routes(r)
	}
}

// Appliers registers every synchronizable entity type.
func Appliers(db postgres.Querier) map[string]syncmod.Applier {
	fillOrgFromProject := func(ctx context.Context, q postgres.Querier, projectID string, org *string) error {
		if *org != "" || projectID == "" {
			return nil
		}
		o, err := projects.FillOrg(ctx, q, projectID)
		if err != nil {
			return err
		}
		*org = o
		return nil
	}
	return map[string]syncmod.Applier{
		"dive":                     &syncmod.StoreApplier[dives.Dive, *dives.Dive]{Store: dives.DiveStore},
		"media_asset":              &syncmod.StoreApplier[dives.MediaAsset, *dives.MediaAsset]{Store: dives.MediaStore},
		"telemetry_stream":         &syncmod.StoreApplier[dives.TelemetryStream, *dives.TelemetryStream]{Store: dives.TelemetryStore},
		"encounter":                &syncmod.StoreApplier[analysis.Encounter, *analysis.Encounter]{Store: analysis.EncounterStore},
		"video_track":              &syncmod.StoreApplier[analysis.Track, *analysis.Track]{Store: analysis.TrackStore},
		"taxonomic_identification": &syncmod.StoreApplier[analysis.Identification, *analysis.Identification]{Store: analysis.IdentificationStore},
		"dive_site":                &syncmod.StoreApplier[projects.Site, *projects.Site]{Store: projects.SiteStore},
		"survey": &syncmod.StoreApplier[projects.Survey, *projects.Survey]{Store: projects.SurveyStore,
			Prepare: func(ctx context.Context, q postgres.Querier, s *projects.Survey) error {
				return fillOrgFromProject(ctx, q, s.ProjectID, &s.OrgID)
			}},
		"persistent_reef_entity": &syncmod.StoreApplier[reef.Entity, *reef.Entity]{Store: reef.EntityStore,
			Prepare: func(ctx context.Context, q postgres.Querier, e *reef.Entity) error {
				return fillOrgFromProject(ctx, q, e.ProjectID, &e.OrgID)
			}},
		"observation": &syncmod.StoreApplier[reef.Observation, *reef.Observation]{Store: reef.ObservationStore,
			Prepare: func(ctx context.Context, q postgres.Querier, o *reef.Observation) error {
				if o.ProjectID == nil {
					return nil
				}
				org := ""
				if o.OrgID != nil {
					org = *o.OrgID
				}
				if err := fillOrgFromProject(ctx, q, *o.ProjectID, &org); err != nil {
					return err
				}
				if org != "" {
					o.OrgID = &org
				}
				return nil
			}},
		"match_proposal": &syncmod.StoreApplier[reef.MatchProposal, *reef.MatchProposal]{Store: reef.MatchStore},
		"contribution": &syncmod.StoreApplier[contributions.Contribution, *contributions.Contribution]{Store: contributions.Store,
			Prepare: func(ctx context.Context, q postgres.Querier, c *contributions.Contribution) error {
				return fillOrgFromProject(ctx, q, c.ProjectID, &c.OrgID)
			}},
		"bucket_list_item": &syncmod.StoreApplier[users.BucketListItem, *users.BucketListItem]{Store: users.BucketStore},
		"review":           syncmod.ReviewApplier{},
		"provenance_event": syncmod.ProvenanceApplier{},
	}
}

// canReadSubject checks visibility of the record provenance is requested for.
func canReadSubject(db postgres.Querier) provenance.CanReadSubject {
	return func(ctx context.Context, p *auth.Principal, subjectType, subjectID string) (bool, error) {
		var err error
		switch subjectType {
		case "dive":
			_, err = dives.DiveStore.Get(ctx, db, p, subjectID)
		case "media_asset":
			_, err = dives.MediaStore.Get(ctx, db, p, subjectID)
		case "encounter":
			_, err = analysis.EncounterStore.Get(ctx, db, p, subjectID)
		case "video_track":
			_, err = analysis.TrackStore.Get(ctx, db, p, subjectID)
		case "taxonomic_identification":
			_, err = analysis.IdentificationStore.Get(ctx, db, p, subjectID)
		case "observation":
			_, err = reef.ObservationStore.Get(ctx, db, p, subjectID)
		case "persistent_reef_entity":
			_, err = reef.EntityStore.Get(ctx, db, p, subjectID)
		case "match_proposal":
			_, err = reef.MatchStore.Get(ctx, db, p, subjectID)
		case "conservation_project":
			_, err = projects.ProjectStore.Get(ctx, db, p, subjectID)
		case "dive_site":
			_, err = projects.SiteStore.Get(ctx, db, p, subjectID)
		case "monitoring_plot":
			_, err = projects.PlotStore.Get(ctx, db, p, subjectID)
		case "survey":
			_, err = projects.SurveyStore.Get(ctx, db, p, subjectID)
		case "organization":
			_, err = orgs.Store.Get(ctx, db, p, subjectID)
		case "contribution":
			_, err = contributions.Store.Get(ctx, db, p, subjectID)
		default:
			return false, httpx.Invalid("subject_type", "is not a known subject type")
		}
		if errors.Is(err, httpx.ErrNotFound) {
			return false, nil
		}
		return err == nil, err
	}
}

// authenticate parses an optional bearer token. Invalid tokens are rejected; absent tokens
// yield an anonymous request (public routes decide what anonymous callers may see).
func authenticate(v *auth.Verifier, resolver Resolver, logger *slog.Logger) func(http.Handler) http.Handler {
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			raw := auth.BearerToken(r)
			if raw == "" {
				next.ServeHTTP(w, r)
				return
			}
			if v == nil || resolver == nil {
				httpx.WriteError(w, r, httpx.ErrUnauthorized)
				return
			}
			claims, err := v.Verify(r.Context(), raw)
			if err != nil {
				logger.DebugContext(r.Context(), "token rejected", "error", err)
				httpx.WriteError(w, r, httpx.ErrUnauthorized)
				return
			}
			p, err := resolver.Resolve(r.Context(), claims)
			if err != nil {
				httpx.WriteError(w, r, err)
				return
			}
			next.ServeHTTP(w, r.WithContext(auth.WithPrincipal(r.Context(), p)))
		})
	}
}

// rateLimit applies a token bucket per user (authenticated) or per IP (anonymous).
func rateLimit(cfg config.RateLimitConfig) func(http.Handler) http.Handler {
	var mu sync.Mutex
	type bucket struct {
		lim  *rate.Limiter
		seen time.Time
	}
	buckets := map[string]*bucket{}
	lastSweep := time.Now()
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			key := "ip:" + r.RemoteAddr
			if p := auth.FromContext(r.Context()); p != nil {
				key = "user:" + p.UserID
			}
			mu.Lock()
			if time.Since(lastSweep) > time.Minute {
				for k, b := range buckets {
					if time.Since(b.seen) > 10*time.Minute {
						delete(buckets, k)
					}
				}
				lastSweep = time.Now()
			}
			b, ok := buckets[key]
			if !ok {
				b = &bucket{lim: rate.NewLimiter(rate.Limit(cfg.PerSecond), cfg.Burst)}
				buckets[key] = b
			}
			b.seen = time.Now()
			allowed := b.lim.Allow()
			mu.Unlock()
			if !allowed {
				w.Header().Set("Retry-After", "1")
				httpx.WriteProblem(w, r, http.StatusTooManyRequests, "rate-limited", "Too many requests; slow down.")
				return
			}
			next.ServeHTTP(w, r)
		})
	}
}

func requireDatabase(db syncmod.Beginner) func(http.Handler) http.Handler {
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			if db == nil {
				httpx.WriteProblem(w, r, http.StatusServiceUnavailable, "database-unavailable", "DATABASE_URL is not configured.")
				return
			}
			next.ServeHTTP(w, r)
		})
	}
}

func requestLogger(logger *slog.Logger) func(http.Handler) http.Handler {
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			start := time.Now()
			ww := middleware.NewWrapResponseWriter(w, r.ProtoMajor)
			next.ServeHTTP(ww, r)
			if strings.HasPrefix(r.URL.Path, "/health") || strings.HasPrefix(r.URL.Path, "/ready") {
				return
			}
			attrs := []slog.Attr{
				slog.String("method", r.Method),
				slog.String("path", r.URL.Path),
				slog.Int("status", ww.Status()),
				slog.Duration("duration", time.Since(start)),
				slog.String("request_id", middleware.GetReqID(r.Context())),
				slog.String("remote", r.RemoteAddr),
			}
			if p := auth.FromContext(r.Context()); p != nil {
				attrs = append(attrs, slog.String("user_id", p.UserID))
			}
			logger.LogAttrs(r.Context(), slog.LevelInfo, "http request", attrs...)
		})
	}
}

// Ensure authz is linked for documentation references.
var _ = authz.Public
var _ = entity.RecordChange
