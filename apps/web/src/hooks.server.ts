import type { Handle } from '@sveltejs/kit';
import { apiFor } from '$lib/server/api';
import { expiresAt, refreshTokens } from '$lib/server/oidc';
import {
	THEME_COOKIE,
	clearSession,
	isExpiring,
	readSession,
	writeSession
} from '$lib/server/session';

/**
 * Backend-for-frontend session handling: the encrypted cookie holds the OIDC tokens; only the
 * user summary reaches pages. Expiring access tokens are refreshed transparently.
 */
export const handle: Handle = async ({ event, resolve }) => {
	let session = readSession(event.cookies);
	if (session && isExpiring(session)) {
		if (session.refresh_token) {
			try {
				const t = await refreshTokens(session.refresh_token, event.fetch);
				session = {
					...session,
					access_token: t.access_token,
					refresh_token: t.refresh_token ?? session.refresh_token,
					id_token: t.id_token ?? session.id_token,
					expires_at: expiresAt(t)
				};
				writeSession(event.cookies, session);
			} catch {
				clearSession(event.cookies);
				session = null;
			}
		} else {
			clearSession(event.cookies);
			session = null;
		}
	}
	event.locals.user = session?.user ?? null;
	event.locals.api = apiFor(event.fetch, session?.access_token);

	const theme = event.cookies.get(THEME_COOKIE);
	event.locals.theme = theme === 'reef-dark' || theme === 'reef-light' ? theme : null;

	return resolve(event, {
		transformPageChunk: ({ html }) =>
			html.replace(
				'%sveltekit.theme%',
				event.locals.theme ? `data-theme="${event.locals.theme}"` : ''
			)
	});
};
