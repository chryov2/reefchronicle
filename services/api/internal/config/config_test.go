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
	if cfg.DatabaseURL != "" || cfg.Auth.IssuerURL != "" {
		t.Errorf("expected no database or issuer by default: %+v", cfg)
	}
}

func TestLoadOverrides(t *testing.T) {
	cfg, err := Load(env(map[string]string{
		"API_ADDR":        "127.0.0.1:9999",
		"DATABASE_URL":    "postgres://u:p@db:5432/x",
		"LOG_LEVEL":       "debug",
		"LOG_FORMAT":      "JSON",
		"OIDC_ISSUER_URL": "https://issuer.example",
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
