package config

import (
	"log/slog"
	"testing"
	"time"
)

func env(values map[string]string) func(string) string {
	return func(key string) string { return values[key] }
}

func TestLoadDefaults(t *testing.T) {
	cfg, err := Load(env(nil))
	if err != nil {
		t.Fatal(err)
	}
	if cfg.Addr != ":8080" || cfg.LogFormat != "text" || cfg.LogLevel != slog.LevelInfo {
		t.Errorf("unexpected defaults: %+v", cfg)
	}
	if cfg.ShutdownTimeout != 10*time.Second {
		t.Errorf("ShutdownTimeout = %v", cfg.ShutdownTimeout)
	}
	if cfg.DatabaseURL != "" {
		t.Errorf("expected no database by default: %+v", cfg)
	}
	// Outside production the embedded development issuer is the default.
	if cfg.Auth.Mode != "dev" || cfg.Auth.IssuerURL != "http://localhost:8080/dev/oidc" {
		t.Errorf("expected dev issuer by default: %+v", cfg.Auth)
	}
}

func TestProductionRefusesDevAuth(t *testing.T) {
	if _, err := Load(env(map[string]string{"APP_ENV": "production", "AUTH_MODE": "dev"})); err == nil {
		t.Error("AUTH_MODE=dev must be refused in production")
	}
	if _, err := Load(env(map[string]string{"APP_ENV": "production"})); err == nil {
		t.Error("production without OIDC_ISSUER_URL must fail")
	}
	cfg, err := Load(env(map[string]string{"APP_ENV": "production", "OIDC_ISSUER_URL": "https://issuer.example"}))
	if err != nil || cfg.Auth.Mode != "oidc" {
		t.Errorf("production with issuer should use oidc mode: %v %+v", err, cfg.Auth)
	}
}

func TestLoadOverrides(t *testing.T) {
	cfg, err := Load(env(map[string]string{
		"API_ADDR":        "127.0.0.1:9999",
		"DATABASE_URL":    "postgres://u:p@db:5432/x",
		"LOG_LEVEL":       "debug",
		"LOG_FORMAT":      "JSON",
		"OIDC_ISSUER_URL": "https://issuer.example",
		"AUTH_MODE":       "oidc",
	}))
	if err != nil {
		t.Fatal(err)
	}
	if cfg.Addr != "127.0.0.1:9999" || cfg.LogLevel != slog.LevelDebug || cfg.LogFormat != "json" {
		t.Errorf("overrides not applied: %+v", cfg)
	}
	if cfg.Auth.IssuerURL != "https://issuer.example" || cfg.Auth.Audience != "reefchronicle-api" {
		t.Errorf("auth config: %+v", cfg.Auth)
	}
}

func TestLoadRejectsInvalidValues(t *testing.T) {
	for _, tc := range []map[string]string{
		{"LOG_LEVEL": "loud"},
		{"LOG_FORMAT": "xml"},
		{"API_SHUTDOWN_TIMEOUT": "soon"},
	} {
		if _, err := Load(env(tc)); err == nil {
			t.Errorf("expected error for %v", tc)
		}
	}
}
