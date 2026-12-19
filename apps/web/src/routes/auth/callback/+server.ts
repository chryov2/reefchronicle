import { error, redirect } from '@sveltejs/kit';
import type { RequestHandler } from './$types';
import { apiFor } from '$lib/server/api';
import { exchangeCode, expiresAt, publicBaseUrl } from '$lib/server/oidc';
import { takeLoginState, writeSession, type SessionUser } from '$lib/server/session';

export const GET: RequestHandler = async ({ url, cookies, fetch }) => {
	const login = takeLoginState(cookies);
	const code = url.searchParams.get('code');
	const state = url.searchParams.get('state');
	if (url.searchParams.get('error')) {
		throw error(400, url.searchParams.get('error_description') ?? 'Sign-in was refused');
	}
	if (!login || !code || !state || state !== login.state) {
		throw error(400, 'Invalid sign-in state. Please start again.');
	}
	const tokens = await exchangeCode(
		{
			code,
			verifier: login.verifier,
			redirectUri: `${publicBaseUrl(url.origin)}/auth/callback`
		},
		fetch
	);
	// The API creates the user on first authenticated call and returns memberships.
	const me = await apiFor(fetch, tokens.access_token).GET('/me');
	if (!me.data) throw error(502, 'Signed in, but the API rejected the token.');
	const user: SessionUser = {
		id: me.data.id,
		email: me.data.email ?? '',
		display_name: me.data.display_name ?? me.data.email ?? 'Diver',
		avatar_url: me.data.avatar_url ?? null,
		global_role: me.data.global_role ?? 'USER',
		memberships: me.data.memberships ?? []
	};
	writeSession(cookies, {
		access_token: tokens.access_token,
		refresh_token: tokens.refresh_token,
		id_token: tokens.id_token,
		expires_at: expiresAt(tokens),
		user
	});
	throw redirect(303, login.return_to || '/');
};
