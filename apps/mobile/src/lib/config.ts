/** Runtime configuration. `EXPO_PUBLIC_*` values are inlined into the bundle by Expo. */
export const API_BASE_URL = process.env.EXPO_PUBLIC_API_BASE_URL ?? 'http://localhost:8080';
export const OIDC_ISSUER_URL =
	process.env.EXPO_PUBLIC_OIDC_ISSUER_URL ?? `${API_BASE_URL}/dev/oidc`;
export const OIDC_CLIENT_ID = process.env.EXPO_PUBLIC_OIDC_CLIENT_ID ?? 'reefchronicle-mobile';
export const OIDC_SCOPES = ['openid', 'profile', 'email', 'offline_access'];
/** Deep-link redirect; `reefchronicle://auth` is accepted by the dev issuer (ADR-0011). */
export const OIDC_REDIRECT_SCHEME = 'reefchronicle';
export const OIDC_REDIRECT_PATH = 'auth';
