import { createCipheriv, createDecipheriv, createHash, randomBytes } from 'node:crypto';
import type { Cookies } from '@sveltejs/kit';
import { env } from '$env/dynamic/private';

/** What the browser-facing app knows about the signed-in person. Tokens never leave the server. */
export interface SessionUser {
	id: string;
	email: string;
	display_name: string;
	avatar_url?: string | null;
	global_role: string;
	memberships: { org_id: string; org_slug: string; org_name: string; role: string }[];
}

export interface Session {
	access_token: string;
	refresh_token?: string;
	/** Unix seconds. */
	expires_at: number;
	id_token?: string;
	user: SessionUser;
}

export const SESSION_COOKIE = 'rc_session';
export const LOGIN_COOKIE = 'rc_login';
export const THEME_COOKIE = 'rc_theme';
const MAX_AGE = 60 * 60 * 24 * 30;

function key(): Buffer {
	const secret = env.WEB_SESSION_SECRET || 'reefchronicle-dev-only-session-secret';
	if (!env.WEB_SESSION_SECRET && process.env.NODE_ENV === 'production') {
		throw new Error('WEB_SESSION_SECRET must be set in production');
	}
	return createHash('sha256').update(secret).digest();
}

/** AES-256-GCM, versioned: v1.<iv>.<ciphertext>.<tag> (base64url). */
export function seal(value: unknown, secretKey: Buffer = key()): string {
	const iv = randomBytes(12);
	const cipher = createCipheriv('aes-256-gcm', secretKey, iv);
	const plaintext = Buffer.from(JSON.stringify(value), 'utf8');
	const ct = Buffer.concat([cipher.update(plaintext), cipher.final()]);
	const tag = cipher.getAuthTag();
	return ['v1', iv, ct, tag]
		.map((p) => (typeof p === 'string' ? p : p.toString('base64url')))
		.join('.');
}

export function unseal<T>(token: string | undefined, secretKey: Buffer = key()): T | null {
	if (!token) return null;
	const [v, ivB, ctB, tagB] = token.split('.');
	if (v !== 'v1' || !ivB || !ctB || !tagB) return null;
	try {
		const decipher = createDecipheriv('aes-256-gcm', secretKey, Buffer.from(ivB, 'base64url'));
		decipher.setAuthTag(Buffer.from(tagB, 'base64url'));
		const pt = Buffer.concat([
			decipher.update(Buffer.from(ctB, 'base64url')),
			decipher.final()
		]);
		return JSON.parse(pt.toString('utf8')) as T;
	} catch {
		return null;
	}
}

const cookieOpts = (maxAge: number) => ({
	path: '/',
	httpOnly: true,
	sameSite: 'lax' as const,
	secure: process.env.NODE_ENV === 'production',
	maxAge
});

export function writeSession(cookies: Cookies, session: Session) {
	cookies.set(SESSION_COOKIE, seal(session), cookieOpts(MAX_AGE));
}

export function readSession(cookies: Cookies): Session | null {
	const s = unseal<Session>(cookies.get(SESSION_COOKIE));
	if (!s || !s.access_token || !s.user) return null;
	return s;
}

export function clearSession(cookies: Cookies) {
	cookies.delete(SESSION_COOKIE, { path: '/' });
}

export interface LoginState {
	state: string;
	verifier: string;
	nonce: string;
	return_to: string;
}

export function writeLoginState(cookies: Cookies, s: LoginState) {
	cookies.set(LOGIN_COOKIE, seal(s), cookieOpts(10 * 60));
}

export function takeLoginState(cookies: Cookies): LoginState | null {
	const s = unseal<LoginState>(cookies.get(LOGIN_COOKIE));
	cookies.delete(LOGIN_COOKIE, { path: '/' });
	return s;
}

/** Access tokens are refreshed a minute before they expire. */
export function isExpiring(session: Session, nowSeconds = Math.floor(Date.now() / 1000)): boolean {
	return session.expires_at - 60 <= nowSeconds;
}
