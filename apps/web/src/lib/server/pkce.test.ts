import { describe, expect, it } from 'vitest';
import { base64url, challengeFor, randomVerifier, safeReturnTo } from './pkce';

describe('pkce', () => {
	it('produces RFC 7636 S256 challenges', () => {
		// Known vector from RFC 7636 appendix B.
		const verifier = 'dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk';
		expect(challengeFor(verifier)).toBe('E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM');
	});
	it('verifiers are url-safe and long enough', () => {
		const v = randomVerifier();
		expect(v).toMatch(/^[A-Za-z0-9_-]{43,128}$/);
		expect(randomVerifier()).not.toBe(v);
	});
	it('base64url strips padding', () => {
		expect(base64url(Buffer.from('a'))).toBe('YQ');
	});
	it('only allows same-origin relative return targets', () => {
		expect(safeReturnTo('/dives?mine=1')).toBe('/dives?mine=1');
		expect(safeReturnTo('//evil.example')).toBe('/');
		expect(safeReturnTo('https://evil.example')).toBe('/');
		expect(safeReturnTo(null, '/me')).toBe('/me');
	});
});
