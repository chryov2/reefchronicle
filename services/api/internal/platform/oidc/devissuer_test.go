package oidc

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"testing"
	"time"

	"github.com/go-chi/chi/v5"

	"reefchronicle/services/api/internal/auth"
)

func newTestIssuer(t *testing.T) (*Issuer, *httptest.Server) {
	t.Helper()
	r := chi.NewRouter()
	srv := httptest.NewServer(r)
	t.Cleanup(srv.Close)
	iss, err := New(Options{Issuer: srv.URL + "/dev/oidc", Audience: "reefchronicle-api"})
	if err != nil {
		t.Fatal(err)
	}
	r.Mount("/dev/oidc", iss.Routes())
	return iss, srv
}

func pkce() (verifier, challenge string) {
	b := make([]byte, 32)
	_, _ = rand.Read(b)
	verifier = base64.RawURLEncoding.EncodeToString(b)
	sum := sha256.Sum256([]byte(verifier))
	return verifier, base64.RawURLEncoding.EncodeToString(sum[:])
}

func TestDiscoveryAndJWKS(t *testing.T) {
	iss, srv := newTestIssuer(t)
	resp, err := http.Get(srv.URL + "/dev/oidc/.well-known/openid-configuration")
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	var doc map[string]any
	_ = json.NewDecoder(resp.Body).Decode(&doc)
	if doc["issuer"] != iss.IssuerURL() || doc["jwks_uri"] != iss.IssuerURL()+"/jwks" {
		t.Fatalf("discovery: %v", doc)
	}
	jw, err := http.Get(doc["jwks_uri"].(string))
	if err != nil {
		t.Fatal(err)
	}
	defer jw.Body.Close()
	var set struct {
		Keys []map[string]any `json:"keys"`
	}
	_ = json.NewDecoder(jw.Body).Decode(&set)
	if len(set.Keys) != 1 || set.Keys[0]["kty"] != "RSA" || set.Keys[0]["d"] != nil {
		t.Fatalf("jwks must expose exactly one public RSA key: %v", set.Keys)
	}
}

func TestAuthorizationCodeFlowWithPKCE(t *testing.T) {
	iss, _ := newTestIssuer(t)
	client := &http.Client{CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	verifier, challenge := pkce()

	// Without a user the picker page is shown.
	authURL := iss.IssuerURL() + "/authorize?" + url.Values{
		"response_type": {"code"}, "client_id": {"desktop"}, "redirect_uri": {"http://127.0.0.1:43123/callback"},
		"state": {"xyz"}, "code_challenge": {challenge}, "code_challenge_method": {"S256"}, "scope": {"openid profile email"},
	}.Encode()
	resp, err := client.Get(authURL)
	if err != nil {
		t.Fatal(err)
	}
	resp.Body.Close()
	if resp.StatusCode != http.StatusOK || !strings.HasPrefix(resp.Header.Get("Content-Type"), "text/html") {
		t.Fatalf("expected picker page, got %d %s", resp.StatusCode, resp.Header.Get("Content-Type"))
	}

	// Choosing a persona redirects with a code.
	resp, err = client.Get(authURL + "&user=dev-diver")
	if err != nil {
		t.Fatal(err)
	}
	resp.Body.Close()
	if resp.StatusCode != http.StatusFound {
		t.Fatalf("expected redirect, got %d", resp.StatusCode)
	}
	loc, _ := url.Parse(resp.Header.Get("Location"))
	code := loc.Query().Get("code")
	if code == "" || loc.Query().Get("state") != "xyz" || loc.Host != "127.0.0.1:43123" {
		t.Fatalf("bad redirect: %s", loc)
	}

	// Wrong verifier is rejected.
	bad, _ := http.PostForm(iss.IssuerURL()+"/token", url.Values{"grant_type": {"authorization_code"}, "code": {code}, "code_verifier": {strings.Repeat("x", 50)}, "client_id": {"desktop"}})
	bad.Body.Close()
	if bad.StatusCode != http.StatusBadRequest {
		t.Fatalf("wrong verifier must fail, got %d", bad.StatusCode)
	}
	// The code is single use, so obtain a fresh one.
	resp, _ = client.Get(authURL + "&user=dev-diver")
	resp.Body.Close()
	loc, _ = url.Parse(resp.Header.Get("Location"))
	code = loc.Query().Get("code")

	tok, err := http.PostForm(iss.IssuerURL()+"/token", url.Values{"grant_type": {"authorization_code"}, "code": {code}, "code_verifier": {verifier},
		"client_id": {"desktop"}, "redirect_uri": {"http://127.0.0.1:43123/callback"}})
	if err != nil {
		t.Fatal(err)
	}
	defer tok.Body.Close()
	var tokens map[string]any
	_ = json.NewDecoder(tok.Body).Decode(&tokens)
	if tok.StatusCode != http.StatusOK || tokens["access_token"] == nil || tokens["refresh_token"] == nil || tokens["id_token"] == nil {
		t.Fatalf("token response: %d %v", tok.StatusCode, tokens)
	}

	// The API verifier accepts the access token and reads identity claims.
	v := auth.NewVerifier("reefchronicle-api")
	v.AddIssuer(iss.IssuerURL(), auth.StaticKeys{Set: iss.PublicKeys()})
	claims, err := v.Verify(context.Background(), tokens["access_token"].(string))
	if err != nil {
		t.Fatal(err)
	}
	if claims.Subject != "dev-diver" || claims.Email != "diver@dev.reefchronicle.local" || claims.Name != "Dana Diver" {
		t.Errorf("claims: %+v", claims)
	}
	// The id token has the client as audience and must not pass as an API token.
	if _, err := v.Verify(context.Background(), tokens["id_token"].(string)); err == nil {
		t.Error("id_token must not be accepted as an API access token")
	}

	// Refresh rotates the token.
	ref, err := http.PostForm(iss.IssuerURL()+"/token", url.Values{"grant_type": {"refresh_token"}, "refresh_token": {tokens["refresh_token"].(string)}})
	if err != nil {
		t.Fatal(err)
	}
	defer ref.Body.Close()
	var refreshed map[string]any
	_ = json.NewDecoder(ref.Body).Decode(&refreshed)
	if ref.StatusCode != http.StatusOK || refreshed["refresh_token"] == tokens["refresh_token"] {
		t.Fatalf("refresh: %d %v", ref.StatusCode, refreshed)
	}
	again, _ := http.PostForm(iss.IssuerURL()+"/token", url.Values{"grant_type": {"refresh_token"}, "refresh_token": {tokens["refresh_token"].(string)}})
	again.Body.Close()
	if again.StatusCode != http.StatusBadRequest {
		t.Error("used refresh token must be rejected")
	}

	// userinfo
	req, _ := http.NewRequest(http.MethodGet, iss.IssuerURL()+"/userinfo", nil)
	req.Header.Set("Authorization", "Bearer "+tokens["access_token"].(string))
	ui, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer ui.Body.Close()
	var info map[string]any
	_ = json.NewDecoder(ui.Body).Decode(&info)
	if info["sub"] != "dev-diver" {
		t.Errorf("userinfo: %v", info)
	}
}

func TestAuthorizeRejectsMissingPKCEAndBadRedirects(t *testing.T) {
	iss, _ := newTestIssuer(t)
	client := &http.Client{CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	base := url.Values{"response_type": {"code"}, "client_id": {"web"}, "redirect_uri": {"http://localhost:5173/cb"}, "user": {"dev-diver"}}
	resp, _ := client.Get(iss.IssuerURL() + "/authorize?" + base.Encode())
	resp.Body.Close()
	if resp.StatusCode != http.StatusBadRequest {
		t.Errorf("missing PKCE must be rejected, got %d", resp.StatusCode)
	}
	_, ch := pkce()
	base.Set("code_challenge", ch)
	base.Set("code_challenge_method", "S256")
	base.Set("redirect_uri", "http://evil.example/cb")
	resp, _ = client.Get(iss.IssuerURL() + "/authorize?" + base.Encode())
	resp.Body.Close()
	if resp.StatusCode != http.StatusBadRequest {
		t.Errorf("non-loopback http redirect must be rejected, got %d", resp.StatusCode)
	}
}

func TestExpiredTokensAreRejected(t *testing.T) {
	iss, _ := newTestIssuer(t)
	tok, err := iss.MintAccessToken("dev-reviewer", -time.Minute)
	if err != nil {
		t.Fatal(err)
	}
	v := auth.NewVerifier("reefchronicle-api")
	v.AddIssuer(iss.IssuerURL(), auth.StaticKeys{Set: iss.PublicKeys()})
	if _, err := v.Verify(context.Background(), tok); err == nil {
		t.Error("expired token must be rejected")
	}
	other := auth.NewVerifier("reefchronicle-api") // issuer not registered
	good, _ := iss.MintAccessToken("dev-reviewer", time.Minute)
	if _, err := other.Verify(context.Background(), good); err == nil {
		t.Error("unknown issuer must be rejected")
	}
}
