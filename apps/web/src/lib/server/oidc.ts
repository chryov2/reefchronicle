import { env } from '$env/dynamic/private';

export interface OidcConfig {
	issuer: string;
	authorization_endpoint: string;
	token_endpoint: string;
	userinfo_endpoint?: string;
	end_session_endpoint?: string;
}

export interface TokenResponse {
	access_token: string;
	token_type: string;
	expires_in?: number;
	refresh_token?: string;
	id_token?: string;
	scope?: string;
}

export function issuerUrl(): string {
	return (env.OIDC_ISSUER_URL || `${apiBaseUrl()}/dev/oidc`).replace(/\/+$/, '');
}

export function clientId(): string {
	return env.OIDC_CLIENT_ID_WEB || 'reefchronicle-web';
}

export function apiBaseUrl(): string {
	return (env.API_BASE_URL || 'http://localhost:8080').replace(/\/+$/, '');
}

export function publicBaseUrl(requestOrigin: string): string {
	return (env.WEB_PUBLIC_BASE_URL || requestOrigin).replace(/\/+$/, '');
}

let cached: { at: number; config: OidcConfig } | null = null;

/** OIDC discovery, cached for ten minutes. Works with any compliant issuer. */
export async function discover(fetchFn: typeof fetch = fetch): Promise<OidcConfig> {
	if (cached && Date.now() - cached.at < 10 * 60 * 1000) return cached.config;
	const res = await fetchFn(`${issuerUrl()}/.well-known/openid-configuration`);
	if (!res.ok) throw new Error(`OIDC discovery failed: HTTP ${res.status}`);
	const config = (await res.json()) as OidcConfig;
	cached = { at: Date.now(), config };
	return config;
}

export async function exchangeCode(
	params: { code: string; verifier: string; redirectUri: string },
	fetchFn: typeof fetch = fetch
): Promise<TokenResponse> {
	const { token_endpoint } = await discover(fetchFn);
	const body = new URLSearchParams({
		grant_type: 'authorization_code',
		code: params.code,
		code_verifier: params.verifier,
		redirect_uri: params.redirectUri,
		client_id: clientId()
	});
	const res = await fetchFn(token_endpoint, {
		method: 'POST',
		headers: { 'content-type': 'application/x-www-form-urlencoded' },
		body
	});
	if (!res.ok) throw new Error(`token exchange failed: HTTP ${res.status} ${await res.text()}`);
	return (await res.json()) as TokenResponse;
}

export async function refreshTokens(
	refreshToken: string,
	fetchFn: typeof fetch = fetch
): Promise<TokenResponse> {
	const { token_endpoint } = await discover(fetchFn);
	const body = new URLSearchParams({
		grant_type: 'refresh_token',
		refresh_token: refreshToken,
		client_id: clientId()
	});
	const res = await fetchFn(token_endpoint, {
		method: 'POST',
		headers: { 'content-type': 'application/x-www-form-urlencoded' },
		body
	});
	if (!res.ok) throw new Error(`token refresh failed: HTTP ${res.status}`);
	return (await res.json()) as TokenResponse;
}

export function expiresAt(t: TokenResponse, nowSeconds = Math.floor(Date.now() / 1000)): number {
	return nowSeconds + (t.expires_in ?? 3600);
}
