// Package auth verifies OIDC bearer tokens and exposes the caller as a Principal.
package auth

import "context"

// Membership is the caller's active role in one organization.
type Membership struct {
	OrgID string
	Role  string
}

// Principal is the authenticated caller. A nil *Principal means anonymous.
type Principal struct {
	UserID     string
	Issuer     string
	Subject    string
	Email      string
	Name       string
	GlobalRole string // USER | ADMIN
	Members    []Membership
}

// RoleIn returns the caller's role in org, or "" when not a member.
func (p *Principal) RoleIn(orgID string) string {
	if p == nil {
		return ""
	}
	for _, m := range p.Members {
		if m.OrgID == orgID {
			return m.Role
		}
	}
	return ""
}

// IsAdmin reports a platform administrator.
func (p *Principal) IsAdmin() bool { return p != nil && p.GlobalRole == "ADMIN" }

type ctxKey struct{}

// WithPrincipal stores p in ctx.
func WithPrincipal(ctx context.Context, p *Principal) context.Context {
	return context.WithValue(ctx, ctxKey{}, p)
}

// FromContext returns the Principal or nil for anonymous requests.
func FromContext(ctx context.Context) *Principal {
	p, _ := ctx.Value(ctxKey{}).(*Principal)
	return p
}
