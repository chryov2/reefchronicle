// Command api is the ReefChronicle shared backend: a modular monolith serving metadata
// sync, organizations, projects, reef histories and collaboration. It never processes video
// or runs AI inference.
package main

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/config"
	"reefchronicle/services/api/internal/httpapi"
	"reefchronicle/services/api/internal/modules/taxonomy"
	"reefchronicle/services/api/internal/modules/users"
	"reefchronicle/services/api/internal/platform/migrate"
	"reefchronicle/services/api/internal/platform/oidc"
	"reefchronicle/services/api/internal/platform/postgres"
	"reefchronicle/services/api/internal/platform/s3"
	"reefchronicle/services/api/migrations"
)

// version is set at build time: -ldflags "-X main.version=..."
var version = "dev"

func main() {
	if err := run(); err != nil {
		fmt.Fprintln(os.Stderr, "api:", err)
		os.Exit(1)
	}
}

func run() error {
	cfg, err := config.Load(os.Getenv)
	if err != nil {
		return err
	}
	logger := newLogger(cfg)
	slog.SetDefault(logger)

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	deps := httpapi.Deps{Logger: logger, Version: version, Config: cfg}

	if cfg.DatabaseURL != "" {
		pool, err := postgres.NewPool(ctx, cfg.DatabaseURL)
		if err != nil {
			return err
		}
		defer pool.Close()
		applied, err := migrate.Up(ctx, pool, migrations.FS)
		if err != nil {
			return fmt.Errorf("migrations: %w", err)
		}
		logger.Info("database ready", "migrations", migrate.Describe(applied))
		deps.DB = pool
		deps.DBPinger = pool
		deps.Resolver = &users.Resolver{DB: pool, AdminEmail: cfg.AdminEmails}

		cache := &taxonomy.Cache{DB: pool, TTL: cfg.Taxonomy.CacheTTL}
		svc := &taxonomy.Service{DB: pool, CacheTTL: cfg.Taxonomy.CacheTTL}
		if cfg.Taxonomy.Enabled {
			svc.Providers = []taxonomy.Provider{
				taxonomy.NewWoRMS(cfg.Taxonomy.WoRMSBaseURL, cfg.Taxonomy.UserAgent, cache, nil),
				taxonomy.NewOBIS(cfg.Taxonomy.OBISBaseURL, cfg.Taxonomy.UserAgent, cache, nil),
			}
		}
		deps.Taxonomy = svc
	} else {
		logger.Warn("DATABASE_URL is not set; data routes answer 503 and /ready reports not_ready")
	}

	// Authentication: any standards-compliant OIDC issuer, plus the embedded dev issuer.
	verifier := auth.NewVerifier(cfg.Auth.Audience)
	switch cfg.Auth.Mode {
	case "dev":
		issuer, err := oidc.New(oidc.Options{Issuer: cfg.PublicBaseURL + "/dev/oidc", Audience: cfg.Auth.Audience, KeyFile: cfg.Auth.DevKeyFile})
		if err != nil {
			return err
		}
		verifier.AddIssuer(issuer.IssuerURL(), auth.StaticKeys{Set: issuer.PublicKeys()})
		deps.DevIssuer = issuer
		logger.Warn("development OIDC issuer enabled; never use AUTH_MODE=dev in production", "issuer", issuer.IssuerURL(),
			"login", issuer.IssuerURL()+"/authorize")
		if cfg.Auth.IssuerURL != "" && cfg.Auth.IssuerURL != issuer.IssuerURL() {
			if err := addRemoteIssuer(ctx, verifier, cfg.Auth.IssuerURL, logger); err != nil {
				logger.Warn("external issuer not registered", "issuer", cfg.Auth.IssuerURL, "error", err)
			}
		}
	default:
		if err := addRemoteIssuer(ctx, verifier, cfg.Auth.IssuerURL, logger); err != nil {
			return err
		}
	}
	deps.Verifier = verifier

	store, err := s3.New(s3.Config{Endpoint: cfg.Storage.Endpoint, Region: cfg.Storage.Region, Bucket: cfg.Storage.Bucket,
		AccessKeyID: cfg.Storage.AccessKeyID, SecretKey: cfg.Storage.SecretKey, ForcePathStyle: cfg.Storage.ForcePathStyle})
	if err != nil {
		logger.Warn("object storage not configured", "error", err)
	} else {
		deps.Storage = store
		deps.StorePing = store
	}

	srv := &http.Server{
		Addr:              cfg.Addr,
		Handler:           httpapi.NewRouter(deps),
		ReadHeaderTimeout: 5 * time.Second,
		ReadTimeout:       30 * time.Second,
		WriteTimeout:      60 * time.Second,
		IdleTimeout:       120 * time.Second,
	}

	errCh := make(chan error, 1)
	go func() {
		logger.Info("api listening", "addr", cfg.Addr, "version", version, "env", cfg.Env, "auth_mode", cfg.Auth.Mode)
		errCh <- srv.ListenAndServe()
	}()

	select {
	case err := <-errCh:
		if !errors.Is(err, http.ErrServerClosed) {
			return err
		}
		return nil
	case <-ctx.Done():
	}

	logger.Info("shutting down")
	shutdownCtx, cancel := context.WithTimeout(context.Background(), cfg.ShutdownTimeout)
	defer cancel()
	return srv.Shutdown(shutdownCtx)
}

func addRemoteIssuer(ctx context.Context, v *auth.Verifier, issuer string, logger *slog.Logger) error {
	keys, err := auth.NewRemoteJWKS(ctx, issuer, nil)
	if err != nil {
		return fmt.Errorf("oidc issuer %s: %w", issuer, err)
	}
	v.AddIssuer(issuer, keys)
	logger.Info("oidc issuer registered", "issuer", issuer)
	return nil
}

func newLogger(cfg config.Config) *slog.Logger {
	opts := &slog.HandlerOptions{Level: cfg.LogLevel}
	if cfg.LogFormat == "json" {
		return slog.New(slog.NewJSONHandler(os.Stderr, opts))
	}
	return slog.New(slog.NewTextHandler(os.Stderr, opts))
}
