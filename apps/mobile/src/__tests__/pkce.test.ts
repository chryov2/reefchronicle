import { createHash } from 'node:crypto';
import {
	base64Decode,
	base64Encode,
	base64UrlEncode,
	buildAuthorizeUrl,
	decodeJwtPayload,
	isValidVerifier,
	makeCodeChallenge,
	makeCodeVerifier,
	needsRefresh,
	tokensFromResponse
} from '../lib/pkce';

const sha256 = async (s: string) => new Uint8Array(createHash('sha256').update(s).digest());

describe('PKCE helpers', () => {
	it('produces a valid verifier of the requested length', () => {
		const random = new Uint8Array(64).map((_, i) => (i * 37) % 256);
		const v = makeCodeVerifier(random, 64);
		expect(v).toHaveLength(64);
		expect(isValidVerifier(v)).toBe(true);
		expect(isValidVerifier('short')).toBe(false);
		expect(makeCodeVerifier(random, 10)).toHaveLength(43);
	});

	it('computes the S256 challenge from RFC 7636 appendix B', async () => {
		const verifier = 'dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk';
		expect(await makeCodeChallenge(verifier, sha256)).toBe(
			'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM'
		);
	});

	it('base64 round-trips without btoa/Buffer', () => {
		const bytes = new Uint8Array([0, 1, 2, 250, 251, 252, 253, 254, 255]);
		const enc = base64Encode(bytes);
		expect(enc).toBe(Buffer.from(bytes).toString('base64'));
		expect([...base64Decode(enc)]).toEqual([...bytes]);
		expect(base64UrlEncode(new Uint8Array([251, 255]))).toBe('-_8');
	});

	it('builds the authorize URL with PKCE S256', () => {
		const url = new URL(
			buildAuthorizeUrl({
				authorizationEndpoint: 'http://localhost:8080/dev/oidc/authorize',
				clientId: 'reefchronicle-mobile',
				redirectUri: 'reefchronicle://auth',
				scopes: ['openid', 'profile'],
				state: 'xyz',
				codeChallenge: 'abc'
			})
		);
		expect(url.searchParams.get('response_type')).toBe('code');
		expect(url.searchParams.get('code_challenge_method')).toBe('S256');
		expect(url.searchParams.get('redirect_uri')).toBe('reefchronicle://auth');
		expect(url.searchParams.get('scope')).toBe('openid profile');
	});

	it('tracks expiry and refresh needs', () => {
		const now = 1_000_000;
		const t = tokensFromResponse(
			{ access_token: 'a', refresh_token: 'r', expires_in: 120 },
			now
		);
		expect(t.expiresAt).toBe(now + 120_000);
		expect(needsRefresh(t, now)).toBe(false);
		expect(needsRefresh(t, now + 61_000)).toBe(true);
		expect(needsRefresh(null)).toBe(true);
	});

	it('decodes a JWT payload without verifying it', () => {
		const payload = Buffer.from(
			JSON.stringify({ sub: 'dev-diver', aud: 'reefchronicle-api' })
		).toString('base64url');
		expect(decodeJwtPayload(`eyJhbGciOiJSUzI1NiJ9.${payload}.sig`)).toEqual({
			sub: 'dev-diver',
			aud: 'reefchronicle-api'
		});
		expect(decodeJwtPayload('garbage')).toBeNull();
	});
});
