# ADR-0011: Embedded development OIDC issuer

Status: accepted · Date: 2026-12-19

## Context

The API authenticates every client (web, desktop, mobile) with OAuth2/OIDC bearer tokens from
a standards-compliant issuer (authorization code + PKCE). Local development and automated
tests still need a functional login without provisioning Keycloak, Dex or a hosted provider,
and without introducing an authentication bypass that could leak into production.

## Decision

`services/api` embeds a minimal OpenID Connect provider under `/dev/oidc`
(`internal/platform/oidc`): discovery document, RSA JWKS, an `authorize` endpoint that renders
a persona picker (five fixed dev users), `token` (authorization-code grant with mandatory PKCE
S256 and rotating refresh tokens) and `userinfo`. Access tokens are ordinary RS256 JWTs with
`iss`, `sub`, `aud`, `exp`, `email`, `name`; the API verifies them with the same verifier used
for external issuers, so clients exercise the real OIDC flow end to end.

The issuer is enabled only when `AUTH_MODE=dev`, which is the default outside production.
`config.Load` **refuses to start** when `APP_ENV=production` and `AUTH_MODE=dev`, and
production requires `OIDC_ISSUER_URL`. There is no header, cookie or query-parameter bypass:
dev mode still requires a signed token.

## Consequences

- Clients are written once against standard OIDC; switching to a real provider is
  configuration (`AUTH_MODE=oidc`, `OIDC_ISSUER_URL`, client ids).
- `cmd/seed` maps the personas to memberships in the demo organization, so permission
  behaviour can be exercised interactively.
- Tokens from the dev issuer are only trusted by an API instance that generated (or loaded via
  `DEV_OIDC_KEY_FILE`) the same key, keeping them meaningless anywhere else.
- Redirect URIs are restricted to `https://`, loopback/LAN `http://`, `reefchronicle://` and
  `exp://` to cover web, desktop (loopback listener) and Expo development.
