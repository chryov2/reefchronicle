package auth

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"strings"
	"time"

	"github.com/lestrrat-go/httprc/v3"
	"github.com/lestrrat-go/jwx/v3/jwk"
	"github.com/lestrrat-go/jwx/v3/jws"
	"github.com/lestrrat-go/jwx/v3/jwt"
)

// Claims are the identity claims the API needs from an access token.
type Claims struct {
	Issuer  string
	Subject string
	Email   string
	Name    string
	Expires time.Time
}

// KeySource returns the JWKS used to verify tokens of one issuer.
type KeySource interface {
	Keys(ctx context.Context) (jwk.Set, error)
}

// Verifier validates bearer tokens from one or more issuers.
type Verifier struct {
	audience string
	issuers  map[string]KeySource
}

// NewVerifier creates a verifier that accepts tokens for audience from the given issuers.
func NewVerifier(audience string) *Verifier {
	return &Verifier{audience: audience, issuers: map[string]KeySource{}}
}

// AddIssuer registers an issuer with its key source. Issuer URLs are compared exactly.
func (v *Verifier) AddIssuer(issuer string, keys KeySource) {
	v.issuers[strings.TrimSuffix(issuer, "/")] = keys
}

// Issuers lists the configured issuer URLs.
func (v *Verifier) Issuers() []string {
	out := make([]string, 0, len(v.issuers))
	for k := range v.issuers {
		out = append(out, k)
	}
	return out
}

// ErrUnauthorized is returned for any invalid or unverifiable token.
var ErrUnauthorized = errors.New("unauthorized")

// Verify parses and validates a compact JWT.
func (v *Verifier) Verify(ctx context.Context, raw string) (Claims, error) {
	// Read the issuer without verifying so we can pick the key set, then verify properly.
	unverified, err := jwt.ParseInsecure([]byte(raw))
	if err != nil {
		return Claims{}, fmt.Errorf("%w: malformed token", ErrUnauthorized)
	}
	iss, _ := unverified.Issuer()
	src, ok := v.issuers[strings.TrimSuffix(iss, "/")]
	if !ok {
		return Claims{}, fmt.Errorf("%w: unknown issuer", ErrUnauthorized)
	}
	set, err := src.Keys(ctx)
	if err != nil {
		return Claims{}, fmt.Errorf("%w: key set unavailable: %v", ErrUnauthorized, err)
	}
	tok, err := jwt.Parse([]byte(raw),
		jwt.WithKeySet(set, jws.WithInferAlgorithmFromKey(true)),
		jwt.WithIssuer(iss),
		jwt.WithAudience(v.audience),
		jwt.WithAcceptableSkew(30*time.Second),
	)
	if err != nil {
		return Claims{}, fmt.Errorf("%w: %v", ErrUnauthorized, err)
	}
	sub, _ := tok.Subject()
	if sub == "" {
		return Claims{}, fmt.Errorf("%w: missing subject", ErrUnauthorized)
	}
	c := Claims{Issuer: iss, Subject: sub}
	c.Expires, _ = tok.Expiration()
	_ = tok.Get("email", &c.Email)
	_ = tok.Get("name", &c.Name)
	return c, nil
}

// RemoteJWKS fetches and caches a JWKS document from a URL (any standards-compliant issuer).
type RemoteJWKS struct {
	url   string
	cache *jwk.Cache
}

// NewRemoteJWKS discovers jwks_uri from issuer's OpenID configuration and starts caching it.
func NewRemoteJWKS(ctx context.Context, issuer string, client *http.Client) (*RemoteJWKS, error) {
	if client == nil {
		client = &http.Client{Timeout: 10 * time.Second}
	}
	jwksURL, err := discoverJWKS(ctx, issuer, client)
	if err != nil {
		return nil, err
	}
	cache, err := jwk.NewCache(ctx, httprc.NewClient(httprc.WithHTTPClient(client)))
	if err != nil {
		return nil, err
	}
	if err := cache.Register(ctx, jwksURL, jwk.WithMinInterval(5*time.Minute)); err != nil {
		return nil, fmt.Errorf("register jwks %s: %w", jwksURL, err)
	}
	return &RemoteJWKS{url: jwksURL, cache: cache}, nil
}

// Keys returns the cached key set.
func (r *RemoteJWKS) Keys(ctx context.Context) (jwk.Set, error) { return r.cache.Lookup(ctx, r.url) }

// StaticKeys serves an in-memory key set (used by the embedded development issuer).
type StaticKeys struct{ Set jwk.Set }

// Keys implements KeySource.
func (s StaticKeys) Keys(context.Context) (jwk.Set, error) { return s.Set, nil }

// BearerToken extracts the token from an Authorization header, or "" when absent.
func BearerToken(r *http.Request) string {
	h := r.Header.Get("Authorization")
	if len(h) > 7 && strings.EqualFold(h[:7], "Bearer ") {
		return strings.TrimSpace(h[7:])
	}
	return ""
}
