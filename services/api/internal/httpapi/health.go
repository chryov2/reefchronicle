package httpapi

import (
	"context"
	"net/http"
	"time"
)

type handlers struct {
	deps Deps
}

type healthResponse struct {
	Status  string `json:"status"`
	Version string `json:"version"`
}

type readinessResponse struct {
	Status string            `json:"status"`
	Checks map[string]string `json:"checks"`
}

// health is the liveness probe: it never touches dependencies.
func (h handlers) health(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, http.StatusOK, healthResponse{Status: "ok", Version: h.deps.Version})
}

// ready reports whether the API can serve traffic that needs PostgreSQL.
func (h handlers) ready(w http.ResponseWriter, r *http.Request) {
	database := "not_configured"
	if h.deps.DB != nil {
		ctx, cancel := context.WithTimeout(r.Context(), 2*time.Second)
		defer cancel()
		if err := h.deps.DB.Ping(ctx); err != nil {
			h.deps.Logger.WarnContext(r.Context(), "readiness: database ping failed", "error", err)
			database = "unavailable"
		} else {
			database = "ok"
		}
	}

	resp := readinessResponse{Status: "ready", Checks: map[string]string{"database": database}}
	status := http.StatusOK
	if database != "ok" {
		resp.Status = "not_ready"
		status = http.StatusServiceUnavailable
	}
	writeJSON(w, status, resp)
}
