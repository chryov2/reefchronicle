// Package migrate applies embedded SQL migrations exactly once, in lexical order.
package migrate

import (
	"context"
	"fmt"
	"io/fs"
	"sort"
	"strings"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

// Applied describes one migration that ran (or was already recorded).
type Applied struct {
	Name string
	New  bool
}

// Up applies every *.sql file in source that is not yet recorded in schema_migrations.
// It takes an advisory lock so concurrent API instances do not race.
func Up(ctx context.Context, pool *pgxpool.Pool, source fs.FS) ([]Applied, error) {
	names, err := fs.Glob(source, "*.sql")
	if err != nil {
		return nil, err
	}
	sort.Strings(names)

	conn, err := pool.Acquire(ctx)
	if err != nil {
		return nil, fmt.Errorf("migrate: acquire connection: %w", err)
	}
	defer conn.Release()

	if _, err := conn.Exec(ctx, `SELECT pg_advisory_lock(727227)`); err != nil {
		return nil, fmt.Errorf("migrate: lock: %w", err)
	}
	defer conn.Exec(context.WithoutCancel(ctx), `SELECT pg_advisory_unlock(727227)`) //nolint:errcheck

	if _, err := conn.Exec(ctx, `CREATE TABLE IF NOT EXISTS schema_migrations (
		name text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())`); err != nil {
		return nil, fmt.Errorf("migrate: ensure table: %w", err)
	}

	done := map[string]bool{}
	rows, err := conn.Query(ctx, `SELECT name FROM schema_migrations`)
	if err != nil {
		return nil, err
	}
	for rows.Next() {
		var n string
		if err := rows.Scan(&n); err != nil {
			rows.Close()
			return nil, err
		}
		done[n] = true
	}
	rows.Close()

	var out []Applied
	for _, name := range names {
		if done[name] {
			out = append(out, Applied{Name: name})
			continue
		}
		body, err := fs.ReadFile(source, name)
		if err != nil {
			return nil, err
		}
		if err := pgx.BeginFunc(ctx, conn, func(tx pgx.Tx) error {
			if _, err := tx.Exec(ctx, string(body)); err != nil {
				return fmt.Errorf("migrate %s: %w", name, err)
			}
			_, err := tx.Exec(ctx, `INSERT INTO schema_migrations (name) VALUES ($1)`, name)
			return err
		}); err != nil {
			return nil, err
		}
		out = append(out, Applied{Name: name, New: true})
	}
	return out, nil
}

// Names lists migration file names in apply order (useful for tests and diagnostics).
func Names(source fs.FS) []string {
	names, _ := fs.Glob(source, "*.sql")
	sort.Strings(names)
	return names
}

// Describe renders a short summary like "0001_foundation (new), 0002_x".
func Describe(applied []Applied) string {
	parts := make([]string, 0, len(applied))
	for _, a := range applied {
		s := strings.TrimSuffix(a.Name, ".sql")
		if a.New {
			s += " (new)"
		}
		parts = append(parts, s)
	}
	return strings.Join(parts, ", ")
}
