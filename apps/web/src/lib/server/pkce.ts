import { createHash, randomBytes } from 'node:crypto';

/** RFC 7636 helpers. Base64url without padding. */
export function base64url(buf: Buffer | Uint8Array): string {
	return Buffer.from(buf)
		.toString('base64')
		.replace(/\+/g, '-')
		.replace(/\//g, '_')
		.replace(/=+$/, '');
}

export function randomVerifier(bytes = 48): string {
	return base64url(randomBytes(bytes));
}

export function challengeFor(verifier: string): string {
	return base64url(createHash('sha256').update(verifier).digest());
}

export function randomState(): string {
	return base64url(randomBytes(24));
}

/** Validates a post-login redirect target: same-origin absolute paths only. */
export function safeReturnTo(value: string | null | undefined, fallback = '/'): string {
	if (!value) return fallback;
	if (!value.startsWith('/') || value.startsWith('//') || value.includes('\\')) return fallback;
	return value;
}
