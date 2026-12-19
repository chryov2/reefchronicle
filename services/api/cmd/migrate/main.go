// Command migrate applies pending database migrations and exits.
//
//	DATABASE_URL=postgres://... go run ./cmd/migrate
package main

import (
	"context"
	"fmt"
	"os"
	"time"

	"reefchronicle/services/api/internal/config"
	"reefchronicle/services/api/internal/platform/migrate"
	"reefchronicle/services/api/internal/platform/postgres"
	"reefchronicle/services/api/migrations"
)

func main() {
	cfg, err := config.Load(os.Getenv)
	if err != nil {
		fmt.Fprintln(os.Stderr, "migrate:", err)
		os.Exit(1)
	}
	if cfg.DatabaseURL == "" {
		fmt.Fprintln(os.Stderr, "migrate: DATABASE_URL is required")
		os.Exit(1)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Minute)
	defer cancel()
	pool, err := postgres.NewPool(ctx, cfg.DatabaseURL)
	if err != nil {
		fmt.Fprintln(os.Stderr, "migrate:", err)
		os.Exit(1)
	}
	defer pool.Close()
	applied, err := migrate.Up(ctx, pool, migrations.FS)
	if err != nil {
		fmt.Fprintln(os.Stderr, "migrate:", err)
		os.Exit(1)
	}
	for _, a := range applied {
		state := "already applied"
		if a.New {
			state = "applied"
		}
		fmt.Printf("%-40s %s\n", a.Name, state)
	}
}
