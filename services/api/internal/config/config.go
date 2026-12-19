// Package config loads API configuration from environment variables.
package config

import (
	"fmt"
	"log/slog"
	"strings"
	"time"
)

// Config is the fully resolved runtime configuration.
type Config struct {
	Env             string // development | test | production
	Addr            string
	PublicBaseURL   string
	DatabaseURL     string
	LogLevel        slog.Level
	LogFormat       string // "text" or "json"
	ShutdownTimeout time.Duration
	Auth            AuthConfig
	Storage         StorageConfig
	CORSOrigins     []string
	RateLimit       RateLimitConfig
	Taxonomy        TaxonomyConfig
	// AdminEmails are granted the ADMIN global role when their account is first created.
	AdminEmails []string
}

// AuthConfig describes the OAuth2/OIDC (PKCE) boundary. Clients obtain tokens from a
// standards-compliant issuer; the API validates bearer tokens against it.
type AuthConfig struct {
	// Mode is "oidc" (external issuer) or "dev" (embedded development issuer, ADR-0011).
	Mode       string
	IssuerURL  string
	Audience   string
	DevKeyFile string
}

// StorageConfig is the S3-compatible object store used for explicitly shared media.
type StorageConfig struct {
	Endpoint       string
	Region         string
	Bucket         string
	AccessKeyID    string
	SecretKey      string
	ForcePathStyle bool
	URLTTL         time.Duration
}

// RateLimitConfig is a token bucket per client (IP for anonymous, user id when authenticated).
type RateLimitConfig struct {
	PerSecond float64
	Burst     int
}

// TaxonomyConfig controls upstream biodiversity providers.
type TaxonomyConfig struct {
	WoRMSBaseURL string
	OBISBaseURL  string
	CacheTTL     time.Duration
	UserAgent    string
	Enabled      bool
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
	boolOf := func(key string, fallback bool) bool {
		switch strings.ToLower(get(key, "")) {
		case "1", "true", "yes", "on":
			return true
		case "0", "false", "no", "off":
			return false
		}
		return fallback
	}

	cfg := Config{
		Env:           strings.ToLower(get("APP_ENV", "development")),
		Addr:          get("API_ADDR", ":8080"),
		PublicBaseURL: strings.TrimSuffix(get("API_PUBLIC_BASE_URL", "http://localhost:8080"), "/"),
		DatabaseURL:   get("DATABASE_URL", ""),
		LogFormat:     strings.ToLower(get("LOG_FORMAT", "text")),
		Auth: AuthConfig{
			Mode:       strings.ToLower(get("AUTH_MODE", "")),
			IssuerURL:  get("OIDC_ISSUER_URL", ""),
			Audience:   get("OIDC_AUDIENCE", "reefchronicle-api"),
			DevKeyFile: get("DEV_OIDC_KEY_FILE", ""),
		},
		Storage: StorageConfig{
			Endpoint:       get("S3_ENDPOINT", "http://localhost:9000"),
			Region:         get("S3_REGION", "us-east-1"),
			Bucket:         get("S3_BUCKET", "reefchronicle-dev"),
			AccessKeyID:    get("S3_ACCESS_KEY_ID", "reefchronicle"),
			SecretKey:      get("S3_SECRET_ACCESS_KEY", "reefchronicle-dev-only"),
			ForcePathStyle: boolOf("S3_FORCE_PATH_STYLE", true),
		},
		Taxonomy: TaxonomyConfig{
			WoRMSBaseURL: get("WORMS_BASE_URL", "https://www.marinespecies.org/rest"),
			OBISBaseURL:  get("OBIS_BASE_URL", "https://api.obis.org/v3"),
			UserAgent:    get("TAXONOMY_USER_AGENT", "ReefChronicle/0.1 (+https://reefchronicle.org)"),
			Enabled:      boolOf("TAXONOMY_PROVIDERS_ENABLED", true),
		},
	}
	if cfg.Env != "development" && cfg.Env != "test" && cfg.Env != "production" {
		return Config{}, fmt.Errorf("APP_ENV must be development, test or production, got %q", cfg.Env)
	}
	if cfg.Auth.Mode == "" {
		if cfg.Env == "production" {
			cfg.Auth.Mode = "oidc"
		} else {
			cfg.Auth.Mode = "dev"
		}
	}
	if cfg.Auth.Mode != "dev" && cfg.Auth.Mode != "oidc" {
		return Config{}, fmt.Errorf("AUTH_MODE must be \"dev\" or \"oidc\", got %q", cfg.Auth.Mode)
	}
	if cfg.Auth.Mode == "dev" && cfg.Env == "production" {
		return Config{}, fmt.Errorf("AUTH_MODE=dev is refused when APP_ENV=production (ADR-0011)")
	}
	if cfg.Auth.Mode == "oidc" && cfg.Auth.IssuerURL == "" {
		return Config{}, fmt.Errorf("OIDC_ISSUER_URL is required when AUTH_MODE=oidc")
	}
	if cfg.Auth.Mode == "dev" && cfg.Auth.IssuerURL == "" {
		cfg.Auth.IssuerURL = cfg.PublicBaseURL + "/dev/oidc"
	}

	if err := cfg.LogLevel.UnmarshalText([]byte(get("LOG_LEVEL", "info"))); err != nil {
		return Config{}, fmt.Errorf("LOG_LEVEL: %w", err)
	}
	if cfg.LogFormat != "text" && cfg.LogFormat != "json" {
		return Config{}, fmt.Errorf("LOG_FORMAT must be \"text\" or \"json\", got %q", cfg.LogFormat)
	}

	var err error
	if cfg.ShutdownTimeout, err = time.ParseDuration(get("API_SHUTDOWN_TIMEOUT", "10s")); err != nil {
		return Config{}, fmt.Errorf("API_SHUTDOWN_TIMEOUT: %w", err)
	}
	if cfg.Storage.URLTTL, err = time.ParseDuration(get("S3_SIGNED_URL_TTL", "15m")); err != nil {
		return Config{}, fmt.Errorf("S3_SIGNED_URL_TTL: %w", err)
	}
	if cfg.Taxonomy.CacheTTL, err = time.ParseDuration(get("TAXONOMY_CACHE_TTL", "720h")); err != nil {
		return Config{}, fmt.Errorf("TAXONOMY_CACHE_TTL: %w", err)
	}

	for _, o := range strings.Split(get("CORS_ALLOWED_ORIGINS", "http://localhost:5173,http://localhost:1420,http://localhost:8081,tauri://localhost,http://tauri.localhost"), ",") {
		if o = strings.TrimSpace(o); o != "" {
			cfg.CORSOrigins = append(cfg.CORSOrigins, o)
		}
	}

	for _, e := range strings.Split(get("ADMIN_EMAILS", ""), ",") {
		if e = strings.TrimSpace(e); e != "" {
			cfg.AdminEmails = append(cfg.AdminEmails, e)
		}
	}

	var ps float64
	if _, err := fmt.Sscanf(get("RATE_LIMIT_PER_SECOND", "20"), "%g", &ps); err != nil || ps <= 0 {
		return Config{}, fmt.Errorf("RATE_LIMIT_PER_SECOND must be a positive number")
	}
	var burst int
	if _, err := fmt.Sscanf(get("RATE_LIMIT_BURST", "60"), "%d", &burst); err != nil || burst <= 0 {
		return Config{}, fmt.Errorf("RATE_LIMIT_BURST must be a positive integer")
	}
	cfg.RateLimit = RateLimitConfig{PerSecond: ps, Burst: burst}
	return cfg, nil
}
