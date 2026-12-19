// Package postgres owns the PostgreSQL/PostGIS connection pool.
package postgres

import (
	"context"
	"fmt"

	"github.com/jackc/pgx/v5/pgxpool"
)

// NewPool parses databaseURL and creates a pool. Connections are established lazily,
// so the API can start (and report not-ready) while the database is unavailable.
func NewPool(ctx context.Context, databaseURL string) (*pgxpool.Pool, error) {
	cfg, err := pgxpool.ParseConfig(databaseURL)
	if err != nil {
		// Do not wrap err: it may echo the URL, including the password.
		return nil, fmt.Errorf("invalid DATABASE_URL")
	}
	return pgxpool.NewWithConfig(ctx, cfg)
}
