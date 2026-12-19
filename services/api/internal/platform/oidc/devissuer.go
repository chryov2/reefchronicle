// Package oidc contains the embedded development OpenID Connect issuer.
//
// It implements enough of OIDC for standards-compliant clients to log in locally with the
// authorization-code flow and PKCE (S256): discovery, JWKS, authorize (with a user picker),
// token (code and refresh grants) and userinfo. It exists only for local development and
// automated tests; main refuses to enable it when APP_ENV=production (ADR-0011).
package oidc

import (
	"crypto/rand"
	"crypto/rsa"
	"crypto/sha256"
	"crypto/x509"
	"encoding/base64"
	"encoding/json"
	"encoding/pem"
	"errors"
	"fmt"
	"html/template"
	"net/http"
	"net/url"
	"os"
	"strings"
	"sync"
	"time"

	"github.com/go-chi/chi/v5"
	"github.com/lestrrat-go/jwx/v3/jwa"
	"github.com/lestrrat-go/jwx/v3/jwk"
	"github.com/lestrrat-go/jwx/v3/jwt"
)

// DevUser is a fixed identity offered on the dev login page.
type DevUser struct {
	Subject string `json:"sub"`
	Email   string `json:"email"`
	Name    string `json:"name"`
	// Description explains the persona on the picker page.
	Description string `json:"description"`
}

// DefaultDevUsers are the personas seeded by cmd/seed with memberships.
var DefaultDevUsers = []DevUser{
	{Subject: "dev-diver", Email: "diver@dev.reefchronicle.local", Name: "Dana Diver", Description: "Recreational diver (owns personal dives)"},
	{Subject: "dev-diver-2", Email: "diver2@dev.reefchronicle.local", Name: "Sam Secondo", Description: "Second recreational diver (stranger to Dana's data)"},
	{Subject: "dev-org-admin", Email: "admin@dev.reefchronicle.local", Name: "Ola Organizer", Description: "Organization administrator of Reef Guardians"},
	{Subject: "dev-researcher", Email: "researcher@dev.reefchronicle.local", Name: "Rae Researcher", Description: "Researcher in Reef Guardians"},
	{Subject: "dev-reviewer", Email: "reviewer@dev.reefchronicle.local", Name: "Vic Verifier", Description: "Expert reviewer in Reef Guardians"},
}

// Options configure the issuer.
type Options struct {
	// Issuer is the full issuer URL, e.g. http://localhost:8080/dev/oidc.
	Issuer string
	// Audience is placed in access tokens.
	Audience string
	// KeyFile optionally persists the RSA key (PEM) across restarts.
	KeyFile string
	// Users offered by the picker. Defaults to DefaultDevUsers.
	Users []DevUser
	// AccessTokenTTL defaults to 1h; RefreshTokenTTL to 30 days.
	AccessTokenTTL  time.Duration
	RefreshTokenTTL time.Duration
}

// Issuer is the in-process development identity provider.
type Issuer struct {
	opts    Options
	key     jwk.Key
	pub     jwk.Set
	mu      sync.Mutex
	codes   map[string]authCode
	refresh map[string]refreshGrant
	now     func() time.Time
}

type authCode struct {
	user        DevUser
	clientID    string
	redirectURI string
	challenge   string
	method      string
	nonce       string
	scope       string
	expires     time.Time
}

type refreshGrant struct {
	user     DevUser
	clientID string
	scope    string
	expires  time.Time
}

// New builds an issuer, generating or loading its RSA key.
func New(opts Options) (*Issuer, error) {
	if opts.Issuer == "" {
		return nil, errors.New("dev oidc: issuer URL is required")
	}
	if opts.Audience == "" {
		return nil, errors.New("dev oidc: audience is required")
	}
	if len(opts.Users) == 0 {
		opts.Users = DefaultDevUsers
	}
	if opts.AccessTokenTTL == 0 {
		opts.AccessTokenTTL = time.Hour
	}
	if opts.RefreshTokenTTL == 0 {
		opts.RefreshTokenTTL = 30 * 24 * time.Hour
	}
	priv, err := loadOrCreateKey(opts.KeyFile)
	if err != nil {
		return nil, err
	}
	key, err := jwk.Import(priv)
	if err != nil {
		return nil, err
	}
	if err := jwk.AssignKeyID(key); err != nil {
		return nil, err
	}
	if err := key.Set(jwk.AlgorithmKey, jwa.RS256()); err != nil {
		return nil, err
	}
	if err := key.Set(jwk.KeyUsageKey, "sig"); err != nil {
		return nil, err
	}
	pub, err := jwk.PublicKeyOf(key)
	if err != nil {
		return nil, err
	}
	set := jwk.NewSet()
	if err := set.AddKey(pub); err != nil {
		return nil, err
	}
	return &Issuer{
		opts:    opts,
		key:     key,
		pub:     set,
		codes:   map[string]authCode{},
		refresh: map[string]refreshGrant{},
		now:     time.Now,
	}, nil
}

func loadOrCreateKey(path string) (*rsa.PrivateKey, error) {
	if path != "" {
		if raw, err := os.ReadFile(path); err == nil {
			block, _ := pem.Decode(raw)
			if block == nil {
				return nil, fmt.Errorf("dev oidc: %s is not PEM", path)
			}
			return x509.ParsePKCS1PrivateKey(block.Bytes)
		}
	}
	priv, err := rsa.GenerateKey(rand.Reader, 2048)
	if err != nil {
		return nil, err
	}
	if path != "" {
		raw := pem.EncodeToMemory(&pem.Block{Type: "RSA PRIVATE KEY", Bytes: x509.MarshalPKCS1PrivateKey(priv)})
		if err := os.WriteFile(path, raw, 0o600); err != nil {
			return nil, fmt.Errorf("dev oidc: write key file: %w", err)
		}
	}
	return priv, nil
}

// IssuerURL returns the configured issuer identifier.
func (i *Issuer) IssuerURL() string { return i.opts.Issuer }

// PublicKeys returns the JWKS for in-process verification.
func (i *Issuer) PublicKeys() jwk.Set { return i.pub }

// Users returns the configured personas.
func (i *Issuer) Users() []DevUser { return i.opts.Users }

// Routes mounts the issuer endpoints relative to the issuer path.
func (i *Issuer) Routes() chi.Router {
	r := chi.NewRouter()
	r.Get("/.well-known/openid-configuration", i.discovery)
	r.Get("/jwks", i.jwks)
	r.Get("/authorize", i.authorize)
	r.Post("/authorize", i.authorize)
	r.Post("/token", i.token)
	r.Get("/userinfo", i.userinfo)
	return r
}

func (i *Issuer) discovery(w http.ResponseWriter, _ *http.Request) {
	base := strings.TrimSuffix(i.opts.Issuer, "/")
	writeJSON(w, http.StatusOK, map[string]any{
		"issuer":                                base,
		"authorization_endpoint":                base + "/authorize",
		"token_endpoint":                        base + "/token",
		"userinfo_endpoint":                     base + "/userinfo",
		"jwks_uri":                              base + "/jwks",
		"response_types_supported":              []string{"code"},
		"grant_types_supported":                 []string{"authorization_code", "refresh_token"},
		"subject_types_supported":               []string{"public"},
		"id_token_signing_alg_values_supported": []string{"RS256"},
		"scopes_supported":                      []string{"openid", "profile", "email", "offline_access"},
		"token_endpoint_auth_methods_supported": []string{"none"},
		"code_challenge_methods_supported":      []string{"S256"},
		"claims_supported":                      []string{"sub", "email", "name"},
	})
}

func (i *Issuer) jwks(w http.ResponseWriter, _ *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Cache-Control", "public, max-age=300")
	_ = json.NewEncoder(w).Encode(i.pub)
}

var pickerTmpl = template.Must(template.New("picker").Parse(`<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>ReefChronicle dev sign-in</title>
<meta name="viewport" content="width=device-width,initial-scale=1">
<style>
body{font-family:system-ui,sans-serif;background:#0b1e33;color:#e6f1f7;margin:0;padding:2rem;display:flex;justify-content:center}
main{max-width:34rem;width:100%}h1{font-weight:600;font-size:1.4rem}p{opacity:.8}
.warn{background:#3a2b14;color:#ffd39a;padding:.6rem .9rem;border-radius:.5rem;font-size:.9rem}
button{display:block;width:100%;text-align:left;margin:.6rem 0;padding:.9rem 1rem;border-radius:.6rem;border:1px solid #2b4e6e;background:#12324f;color:#e6f1f7;cursor:pointer;font-size:1rem}
button:hover{background:#1a4266}small{display:block;opacity:.7;margin-top:.2rem}
</style></head><body><main>
<h1>ReefChronicle development sign-in</h1>
<p class="warn">Development identity provider. Not for production use.</p>
<p>Signing in to <strong>{{.ClientID}}</strong>. Choose a persona:</p>
<form method="post">
{{range .Hidden}}<input type="hidden" name="{{.Name}}" value="{{.Value}}">{{end}}
{{range .Users}}<button type="submit" name="user" value="{{.Subject}}">{{.Name}}<small>{{.Email}} · {{.Description}}</small></button>{{end}}
</form></main></body></html>`))

type hiddenField struct{ Name, Value string }

func (i *Issuer) authorize(w http.ResponseWriter, r *http.Request) {
	if err := r.ParseForm(); err != nil {
		http.Error(w, "bad request", http.StatusBadRequest)
		return
	}
	q := r.Form
	clientID := q.Get("client_id")
	redirectURI := q.Get("redirect_uri")
	state := q.Get("state")
	if q.Get("response_type") != "code" || clientID == "" || redirectURI == "" {
		http.Error(w, "response_type=code, client_id and redirect_uri are required", http.StatusBadRequest)
		return
	}
	ru, err := url.Parse(redirectURI)
	if err != nil || !(ru.Scheme == "http" || ru.Scheme == "https" || ru.Scheme == "reefchronicle" || ru.Scheme == "exp") {
		http.Error(w, "invalid redirect_uri", http.StatusBadRequest)
		return
	}
	if ru.Scheme == "http" && !(ru.Hostname() == "localhost" || ru.Hostname() == "127.0.0.1" || strings.HasPrefix(ru.Hostname(), "192.168.") || strings.HasPrefix(ru.Hostname(), "10.")) {
		http.Error(w, "http redirect_uri must be a loopback or LAN address", http.StatusBadRequest)
		return
	}
	challenge := q.Get("code_challenge")
	if challenge == "" || q.Get("code_challenge_method") != "S256" {
		http.Error(w, "PKCE with code_challenge_method=S256 is required", http.StatusBadRequest)
		return
	}

	userSub := q.Get("user")
	var user *DevUser
	for _, u := range i.opts.Users {
		if u.Subject == userSub {
			u := u
			user = &u
		}
	}
	if user == nil {
		var hidden []hiddenField
		for k, vs := range q {
			if k == "user" {
				continue
			}
			for _, v := range vs {
				hidden = append(hidden, hiddenField{Name: k, Value: v})
			}
		}
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		_ = pickerTmpl.Execute(w, map[string]any{"ClientID": clientID, "Hidden": hidden, "Users": i.opts.Users})
		return
	}

	code := randomToken()
	i.mu.Lock()
	i.gc()
	i.codes[code] = authCode{
		user: *user, clientID: clientID, redirectURI: redirectURI, challenge: challenge,
		method: "S256", nonce: q.Get("nonce"), scope: q.Get("scope"), expires: i.now().Add(5 * time.Minute),
	}
	i.mu.Unlock()

	out := ru.Query()
	out.Set("code", code)
	if state != "" {
		out.Set("state", state)
	}
	ru.RawQuery = out.Encode()
	http.Redirect(w, r, ru.String(), http.StatusFound)
}

func (i *Issuer) token(w http.ResponseWriter, r *http.Request) {
	if err := r.ParseForm(); err != nil {
		oauthError(w, "invalid_request", "cannot parse form")
		return
	}
	switch r.PostForm.Get("grant_type") {
	case "authorization_code":
		i.codeGrant(w, r)
	case "refresh_token":
		i.refreshGrant(w, r)
	default:
		oauthError(w, "unsupported_grant_type", "use authorization_code or refresh_token")
	}
}

func (i *Issuer) codeGrant(w http.ResponseWriter, r *http.Request) {
	f := r.PostForm
	i.mu.Lock()
	ac, ok := i.codes[f.Get("code")]
	delete(i.codes, f.Get("code")) // single use
	i.mu.Unlock()
	if !ok || i.now().After(ac.expires) {
		oauthError(w, "invalid_grant", "unknown or expired code")
		return
	}
	if f.Get("client_id") != "" && f.Get("client_id") != ac.clientID {
		oauthError(w, "invalid_grant", "client_id mismatch")
		return
	}
	if f.Get("redirect_uri") != "" && f.Get("redirect_uri") != ac.redirectURI {
		oauthError(w, "invalid_grant", "redirect_uri mismatch")
		return
	}
	if !verifyPKCE(f.Get("code_verifier"), ac.challenge) {
		oauthError(w, "invalid_grant", "PKCE verification failed")
		return
	}
	i.issueTokens(w, ac.user, ac.clientID, ac.scope, ac.nonce)
}

func (i *Issuer) refreshGrant(w http.ResponseWriter, r *http.Request) {
	tok := r.PostForm.Get("refresh_token")
	i.mu.Lock()
	g, ok := i.refresh[tok]
	if ok {
		delete(i.refresh, tok) // rotate
	}
	i.mu.Unlock()
	if !ok || i.now().After(g.expires) {
		oauthError(w, "invalid_grant", "unknown or expired refresh token")
		return
	}
	i.issueTokens(w, g.user, g.clientID, g.scope, "")
}

func (i *Issuer) issueTokens(w http.ResponseWriter, user DevUser, clientID, scope, nonce string) {
	now := i.now()
	access, err := i.sign(user, clientID, scope, nonce, now, i.opts.AccessTokenTTL, i.opts.Audience)
	if err != nil {
		oauthError(w, "server_error", err.Error())
		return
	}
	idTok, err := i.sign(user, clientID, scope, nonce, now, i.opts.AccessTokenTTL, clientID)
	if err != nil {
		oauthError(w, "server_error", err.Error())
		return
	}
	refresh := randomToken()
	i.mu.Lock()
	i.refresh[refresh] = refreshGrant{user: user, clientID: clientID, scope: scope, expires: now.Add(i.opts.RefreshTokenTTL)}
	i.mu.Unlock()
	w.Header().Set("Cache-Control", "no-store")
	writeJSON(w, http.StatusOK, map[string]any{
		"access_token":  string(access),
		"id_token":      string(idTok),
		"refresh_token": refresh,
		"token_type":    "Bearer",
		"expires_in":    int(i.opts.AccessTokenTTL.Seconds()),
		"scope":         scope,
	})
}

func (i *Issuer) sign(user DevUser, clientID, scope, nonce string, now time.Time, ttl time.Duration, audience string) ([]byte, error) {
	b := jwt.NewBuilder().
		Issuer(strings.TrimSuffix(i.opts.Issuer, "/")).
		Subject(user.Subject).
		Audience([]string{audience}).
		IssuedAt(now).
		Expiration(now.Add(ttl)).
		JwtID(randomToken()).
		Claim("email", user.Email).
		Claim("name", user.Name).
		Claim("azp", clientID)
	if scope != "" {
		b = b.Claim("scope", scope)
	}
	if nonce != "" {
		b = b.Claim("nonce", nonce)
	}
	tok, err := b.Build()
	if err != nil {
		return nil, err
	}
	return jwt.Sign(tok, jwt.WithKey(jwa.RS256(), i.key))
}

// MintAccessToken issues an access token directly (tests and scripted clients).
func (i *Issuer) MintAccessToken(subject string, ttl time.Duration) (string, error) {
	for _, u := range i.opts.Users {
		if u.Subject == subject {
			raw, err := i.sign(u, "test", "openid", "", i.now(), ttl, i.opts.Audience)
			return string(raw), err
		}
	}
	return "", fmt.Errorf("dev oidc: unknown user %q", subject)
}

func (i *Issuer) userinfo(w http.ResponseWriter, r *http.Request) {
	h := r.Header.Get("Authorization")
	if !strings.HasPrefix(strings.ToLower(h), "bearer ") {
		w.Header().Set("WWW-Authenticate", "Bearer")
		http.Error(w, "unauthorized", http.StatusUnauthorized)
		return
	}
	tok, err := jwt.Parse([]byte(strings.TrimSpace(h[7:])), jwt.WithKeySet(i.pub), jwt.WithIssuer(strings.TrimSuffix(i.opts.Issuer, "/")))
	if err != nil {
		http.Error(w, "unauthorized", http.StatusUnauthorized)
		return
	}
	sub, _ := tok.Subject()
	for _, u := range i.opts.Users {
		if u.Subject == sub {
			writeJSON(w, http.StatusOK, map[string]any{"sub": u.Subject, "email": u.Email, "name": u.Name, "email_verified": true})
			return
		}
	}
	http.Error(w, "unauthorized", http.StatusUnauthorized)
}

func (i *Issuer) gc() {
	now := i.now()
	for k, v := range i.codes {
		if now.After(v.expires) {
			delete(i.codes, k)
		}
	}
	for k, v := range i.refresh {
		if now.After(v.expires) {
			delete(i.refresh, k)
		}
	}
}

func verifyPKCE(verifier, challenge string) bool {
	if len(verifier) < 43 || len(verifier) > 128 {
		return false
	}
	sum := sha256.Sum256([]byte(verifier))
	return base64.RawURLEncoding.EncodeToString(sum[:]) == challenge
}

func randomToken() string {
	b := make([]byte, 32)
	_, _ = rand.Read(b)
	return base64.RawURLEncoding.EncodeToString(b)
}

func oauthError(w http.ResponseWriter, code, desc string) {
	w.Header().Set("Cache-Control", "no-store")
	writeJSON(w, http.StatusBadRequest, map[string]string{"error": code, "error_description": desc})
}

func writeJSON(w http.ResponseWriter, status int, body any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(body)
}
