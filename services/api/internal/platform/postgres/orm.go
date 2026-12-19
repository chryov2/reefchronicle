package postgres

import (
	"context"
	"errors"
	"fmt"
	"reflect"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"
)

// Querier is satisfied by *pgxpool.Pool, *pgxpool.Conn and pgx.Tx.
type Querier interface {
	Exec(ctx context.Context, sql string, args ...any) (pgconn.CommandTag, error)
	Query(ctx context.Context, sql string, args ...any) (pgx.Rows, error)
	QueryRow(ctx context.Context, sql string, args ...any) pgx.Row
}

var (
	// ErrNotFound is returned when a row does not exist (or is soft-deleted).
	ErrNotFound = errors.New("not found")
	// ErrVersionConflict is returned when an optimistic-concurrency check fails.
	ErrVersionConflict = errors.New("version conflict")
	// ErrDuplicate is returned when a unique constraint is violated.
	ErrDuplicate = errors.New("duplicate")
)

// IsUniqueViolation reports whether err is a PostgreSQL unique_violation.
func IsUniqueViolation(err error) bool {
	var pgErr *pgconn.PgError
	return errors.As(err, &pgErr) && pgErr.Code == "23505"
}

// Audit is embedded by every versioned entity.
type Audit struct {
	CreatedAt time.Time  `db:"created_at" json:"created_at"`
	UpdatedAt time.Time  `db:"updated_at" json:"updated_at"`
	Version   int        `db:"version"    json:"version"`
	DeletedAt *time.Time `db:"deleted_at" json:"deleted_at,omitempty"`
}

type column struct {
	name  string
	index []int
}

var columnCache sync.Map // reflect.Type -> []column

// columnsOf returns the db-tagged columns of a struct type (embedded structs are flattened).
func columnsOf(t reflect.Type) []column {
	if v, ok := columnCache.Load(t); ok {
		return v.([]column)
	}
	var cols []column
	var walk func(t reflect.Type, prefix []int)
	walk = func(t reflect.Type, prefix []int) {
		for i := 0; i < t.NumField(); i++ {
			f := t.Field(i)
			idx := append(append([]int{}, prefix...), i)
			tag := f.Tag.Get("db")
			if f.Anonymous && tag == "" && f.Type.Kind() == reflect.Struct {
				walk(f.Type, idx)
				continue
			}
			if tag == "" || tag == "-" || !f.IsExported() {
				continue
			}
			cols = append(cols, column{name: tag, index: idx})
		}
	}
	walk(t, nil)
	columnCache.Store(t, cols)
	return cols
}

func quote(col string) string { return `"` + col + `"` }

// Insert writes v (a struct pointer or value with db tags) into table.
func Insert(ctx context.Context, q Querier, table string, v any) error {
	rv := reflect.Indirect(reflect.ValueOf(v))
	cols := columnsOf(rv.Type())
	names := make([]string, 0, len(cols))
	places := make([]string, 0, len(cols))
	args := make([]any, 0, len(cols))
	for _, c := range cols {
		if c.name == "created_at" || c.name == "updated_at" || c.name == "geom" {
			continue // database defaults / trigger-maintained
		}
		names = append(names, quote(c.name))
		places = append(places, fmt.Sprintf("$%d", len(args)+1))
		args = append(args, rv.FieldByIndex(c.index).Interface())
	}
	sql := fmt.Sprintf("INSERT INTO %s (%s) VALUES (%s)", table, strings.Join(names, ", "), strings.Join(places, ", "))
	if _, err := q.Exec(ctx, sql, args...); err != nil {
		if IsUniqueViolation(err) {
			return fmt.Errorf("%w: %v", ErrDuplicate, err)
		}
		return err
	}
	return nil
}

// Get loads one live row by id.
func Get[T any](ctx context.Context, q Querier, table, id string) (T, error) {
	return One[T](ctx, q, fmt.Sprintf(`SELECT * FROM %s WHERE id = $1 AND deleted_at IS NULL`, table), id)
}

// One runs a query expected to return one row mapped onto T.
func One[T any](ctx context.Context, q Querier, sql string, args ...any) (T, error) {
	var zero T
	rows, err := q.Query(ctx, sql, args...)
	if err != nil {
		return zero, err
	}
	out, err := pgx.CollectOneRow(rows, pgx.RowToStructByNameLax[T])
	if errors.Is(err, pgx.ErrNoRows) {
		return zero, ErrNotFound
	}
	return out, err
}

// Many runs a query and maps all rows onto []T.
func Many[T any](ctx context.Context, q Querier, sql string, args ...any) ([]T, error) {
	rows, err := q.Query(ctx, sql, args...)
	if err != nil {
		return nil, err
	}
	out, err := pgx.CollectRows(rows, pgx.RowToStructByNameLax[T])
	if err != nil {
		return nil, err
	}
	if out == nil {
		out = []T{}
	}
	return out, nil
}

// Update overwrites every mutable column of the row identified by v's "id" column, provided
// the stored version equals expectedVersion. On success v's version is incremented in place
// (when v is a pointer) and updated_at refreshed.
func Update(ctx context.Context, q Querier, table string, v any, expectedVersion int) error {
	ptr := reflect.ValueOf(v)
	rv := reflect.Indirect(ptr)
	cols := columnsOf(rv.Type())
	sets := make([]string, 0, len(cols))
	args := []any{}
	var id any
	var versionField, updatedField reflect.Value
	for _, c := range cols {
		fv := rv.FieldByIndex(c.index)
		switch c.name {
		case "id":
			id = fv.Interface()
			continue
		case "created_at", "deleted_at", "geom":
			continue
		case "version":
			versionField = fv
			continue
		case "updated_at":
			updatedField = fv
			continue
		}
		args = append(args, fv.Interface())
		sets = append(sets, fmt.Sprintf("%s = $%d", quote(c.name), len(args)))
	}
	sets = append(sets, "version = version + 1", "updated_at = now()")
	args = append(args, id, expectedVersion)
	sql := fmt.Sprintf(`UPDATE %s SET %s WHERE id = $%d AND version = $%d AND deleted_at IS NULL RETURNING version, updated_at`,
		table, strings.Join(sets, ", "), len(args)-1, len(args))
	var newVersion int
	var updatedAt time.Time
	if err := q.QueryRow(ctx, sql, args...).Scan(&newVersion, &updatedAt); err != nil {
		if errors.Is(err, pgx.ErrNoRows) {
			var exists bool
			_ = q.QueryRow(ctx, fmt.Sprintf(`SELECT EXISTS (SELECT 1 FROM %s WHERE id = $1 AND deleted_at IS NULL)`, table), id).Scan(&exists)
			if exists {
				return ErrVersionConflict
			}
			return ErrNotFound
		}
		if IsUniqueViolation(err) {
			return fmt.Errorf("%w: %v", ErrDuplicate, err)
		}
		return err
	}
	if ptr.Kind() == reflect.Pointer {
		if versionField.IsValid() && versionField.CanSet() {
			versionField.SetInt(int64(newVersion))
		}
		if updatedField.IsValid() && updatedField.CanSet() {
			updatedField.Set(reflect.ValueOf(updatedAt))
		}
	}
	return nil
}

// SoftDelete marks a row deleted and bumps its version. Returns the new version.
func SoftDelete(ctx context.Context, q Querier, table, id string) (int, error) {
	var v int
	err := q.QueryRow(ctx, fmt.Sprintf(`UPDATE %s SET deleted_at = now(), updated_at = now(), version = version + 1
		WHERE id = $1 AND deleted_at IS NULL RETURNING version`, table), id).Scan(&v)
	if errors.Is(err, pgx.ErrNoRows) {
		return 0, ErrNotFound
	}
	return v, err
}

// Exists reports whether a live row with id exists in table.
func Exists(ctx context.Context, q Querier, table, id string) (bool, error) {
	var ok bool
	err := q.QueryRow(ctx, fmt.Sprintf(`SELECT EXISTS (SELECT 1 FROM %s WHERE id = $1 AND deleted_at IS NULL)`, table), id).Scan(&ok)
	return ok, err
}

// IsForeignKeyViolation reports whether err is a PostgreSQL foreign-key violation (23503),
// e.g. a synced record referencing a parent that was never pushed or was rejected.
func IsForeignKeyViolation(err error) bool {
	var pgErr *pgconn.PgError
	return errors.As(err, &pgErr) && pgErr.Code == "23503"
}
