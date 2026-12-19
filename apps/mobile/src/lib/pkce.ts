/**
 * PKCE helpers (RFC 7636). Pure functions so they can be unit-tested; the SHA-256 digest is
 * injected (expo-crypto at runtime, Node's WebCrypto in tests).
 */

export type Sha256 = (input: string) => Promise<ArrayBuffer | Uint8Array>;

const UNRESERVED = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~';

const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

/** Standard base64 without relying on btoa/Buffer (both vary across RN runtimes). */
export function base64Encode(bytes: Uint8Array): string {
	let out = '';
	for (let i = 0; i < bytes.length; i += 3) {
		const a = bytes[i]!;
		const b = bytes[i + 1];
		const c = bytes[i + 2];
		const n = (a << 16) | ((b ?? 0) << 8) | (c ?? 0);
		out += B64[(n >> 18) & 63]! + B64[(n >> 12) & 63]!;
		out += b == null ? '=' : B64[(n >> 6) & 63]!;
		out += c == null ? '=' : B64[n & 63]!;
	}
	return out;
}

export function base64Decode(b64: string): Uint8Array {
	const clean = b64.replace(/[^A-Za-z0-9+/]/g, '');
	const out: number[] = [];
	for (let i = 0; i < clean.length; i += 4) {
		const n =
			(B64.indexOf(clean[i]!) << 18) |
			(B64.indexOf(clean[i + 1] ?? 'A') << 12) |
			(B64.indexOf(clean[i + 2] ?? 'A') << 6) |
			B64.indexOf(clean[i + 3] ?? 'A');
		out.push((n >> 16) & 255);
		if (clean[i + 2] != null) out.push((n >> 8) & 255);
		if (clean[i + 3] != null) out.push(n & 255);
	}
	return new Uint8Array(out);
}

export function base64UrlEncode(bytes: Uint8Array): string {
	return base64Encode(bytes).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** Code verifier of `length` unreserved characters (43–128 per spec). */
export function makeCodeVerifier(randomBytes: Uint8Array, length = 64): string {
	const n = Math.min(128, Math.max(43, length));
	let out = '';
	for (let i = 0; i < n; i++) {
		const byte = randomBytes[i % randomBytes.length] ?? 0;
		out += UNRESERVED[byte % UNRESERVED.length];
	}
	return out;
}

export async function makeCodeChallenge(verifier: string, sha256: Sha256): Promise<string> {
	const digest = await sha256(verifier);
	const bytes = digest instanceof Uint8Array ? digest : new Uint8Array(digest);
	return base64UrlEncode(bytes);
}

export function isValidVerifier(v: string): boolean {
	return v.length >= 43 && v.length <= 128 && [...v].every((c) => UNRESERVED.includes(c));
}

/** Builds the authorize URL for the code flow with PKCE (S256). */
export function buildAuthorizeUrl(params: {
	authorizationEndpoint: string;
	clientId: string;
	redirectUri: string;
	scopes: string[];
	state: string;
	codeChallenge: string;
}): string {
	const q = new URLSearchParams({
		response_type: 'code',
		client_id: params.clientId,
		redirect_uri: params.redirectUri,
		scope: params.scopes.join(' '),
		state: params.state,
		code_challenge: params.codeChallenge,
		code_challenge_method: 'S256'
	});
	return `${params.authorizationEndpoint}?${q.toString()}`;
}

export interface TokenResponse {
	access_token: string;
	refresh_token?: string;
	id_token?: string;
	token_type?: string;
	expires_in?: number;
}

export interface StoredTokens {
	accessToken: string;
	refreshToken?: string;
	idToken?: string;
	/** Epoch ms when the access token expires (with a safety margin applied on read). */
	expiresAt: number;
}

export function tokensFromResponse(r: TokenResponse, now = Date.now()): StoredTokens {
	return {
		accessToken: r.access_token,
		refreshToken: r.refresh_token,
		idToken: r.id_token,
		expiresAt: now + Math.max(30, r.expires_in ?? 3600) * 1000
	};
}

/** True when the token should be refreshed (expired or within `marginMs`). */
export function needsRefresh(t: StoredTokens | null, now = Date.now(), marginMs = 60_000): boolean {
	return !t || t.expiresAt - marginMs <= now;
}

/** Minimal JWT payload decode (no verification; the API verifies). */
export function decodeJwtPayload(token: string): Record<string, unknown> | null {
	const part = token.split('.')[1];
	if (!part) return null;
	try {
		const b64 = part.replace(/-/g, '+').replace(/_/g, '/');
		const json = new TextDecoder().decode(base64Decode(b64));
		return JSON.parse(json) as Record<string, unknown>;
	} catch {
		return null;
	}
}
