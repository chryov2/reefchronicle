// Package ops serves liveness and readiness probes.
package ops

import (
	"context"
	"net/http"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/httpx"
)

// Pinger is satisfied by *pgxpool.Pool and the S3 client.
type Pinger interface {
	Ping(ctx context.Context) error
}

// Handler serves /health and /ready.
type Handler struct {
	Version string
	DB      Pinger // nil when not configured
	Storage Pinger // nil when not configured
	Logger  interface {
		WarnContext(ctx context.Context, msg string, args ...any)
	}
}

// Routes mounts the probes.
func (h *Handler) Routes(r chi.Router) {
	r.Get("/health", h.health)
	r.Get("/ready", h.ready)
}

func (h *Handler) health(w http.ResponseWriter, _ *http.Request) {
	httpx.WriteJSON(w, http.StatusOK, map[string]string{"status": "ok", "version": h.Version})
}

func (h *Handler) ready(w http.ResponseWriter, r *http.Request) {
	checks := map[string]string{}
	check := func(name string, p Pinger) {
		if p == nil {
			checks[name] = "not_configured"
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 2*time.Second)
		defer cancel()
		if err := p.Ping(ctx); err != nil {
			if h.Logger != nil {
				h.Logger.WarnContext(r.Context(), "readiness: dependency ping failed", "dependency", name, "error", err)
			}
			checks[name] = "unavailable"
			return
		}
		checks[name] = "ok"
	}
	check("database", h.DB)
	check("object_storage", h.Storage)
	status := "ready"
	code := http.StatusOK
	if checks["database"] != "ok" {
		status, code = "not_ready", http.StatusServiceUnavailable
	}
	httpx.WriteJSON(w, code, map[string]any{"status": status, "checks": checks})
}
