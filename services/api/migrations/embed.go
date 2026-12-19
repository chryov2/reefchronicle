// Package migrations embeds the SQL schema migrations. Files are applied in lexical order
// by internal/platform/migrate; each file runs once inside a transaction.
package migrations

import "embed"

//go:embed *.sql
var FS embed.FS
