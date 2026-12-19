// Package config loads API configuration from environment variables.
package config

import (
	"fmt"
	"log/slog"
	"strings"
	"time"
)

type Config struct {
	Addr            string
	DatabaseURL     string
	LogLevel        slog.Level
	LogFormat       string // "text" or "json"
	ShutdownTimeout time.Duration
	Auth            AuthConfig
}

// AuthConfig describes the OAuth2/OIDC (PKCE) boundary. Clients obtain tokens from a
// standards-compliant issuer; the API will validate bearer tokens against it.
// Phase 0 only loads this configuration — no endpoint is protected yet.
type AuthConfig struct {
	IssuerURL string
	Audience  string
}

// Load reads configuration using getenv (normally os.Getenv). Unset values fall back to
// local-development defaults.
func Load(getenv func(string) string) (Config, error) {
	get := func(key, fallback string) string {
		if v := strings.TrimSpace(getenv(key)); v != "" {
			return v
		}
		return fallback
	}

	cfg := Config{
		Addr:        get("API_ADDR", ":8080"),
		DatabaseURL: get("DATABASE_URL", ""),
		LogFormat:   strings.ToLower(get("LOG_FORMAT", "text")),
		Auth: AuthConfig{
			IssuerURL: get("OIDC_ISSUER_URL", ""),
			Audience:  get("OIDC_AUDIENCE", "reefchronicle-api"),
		},
	}

	if err := cfg.LogLevel.UnmarshalText([]byte(get("LOG_LEVEL", "info"))); err != nil {
		return Config{}, fmt.Errorf("LOG_LEVEL: %w", err)
	}
	if cfg.LogFormat != "text" && cfg.LogFormat != "json" {
		return Config{}, fmt.Errorf("LOG_FORMAT must be \"text\" or \"json\", got %q", cfg.LogFormat)
	}

	timeout, err := time.ParseDuration(get("API_SHUTDOWN_TIMEOUT", "10s"))
	if err != nil {
		return Config{}, fmt.Errorf("API_SHUTDOWN_TIMEOUT: %w", err)
	}
	cfg.ShutdownTimeout = timeout

	return cfg, nil
}
