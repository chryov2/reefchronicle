import { redirect } from '@sveltejs/kit';
import type { RequestHandler } from './$types';
import { challengeFor, randomState, randomVerifier, safeReturnTo } from '$lib/server/pkce';
import { clientId, discover, publicBaseUrl } from '$lib/server/oidc';
import { writeLoginState } from '$lib/server/session';

/** Starts the OIDC authorization-code + PKCE flow. */
export const GET: RequestHandler = async ({ url, cookies, fetch }) => {
	const config = await discover(fetch);
	const verifier = randomVerifier();
	const state = randomState();
	const nonce = randomState();
	const return_to = safeReturnTo(url.searchParams.get('return_to'));
	writeLoginState(cookies, { state, verifier, nonce, return_to });

	const authorize = new URL(config.authorization_endpoint);
	authorize.searchParams.set('response_type', 'code');
	authorize.searchParams.set('client_id', clientId());
	authorize.searchParams.set('redirect_uri', `${publicBaseUrl(url.origin)}/auth/callback`);
	authorize.searchParams.set('scope', 'openid profile email offline_access');
	authorize.searchParams.set('state', state);
	authorize.searchParams.set('nonce', nonce);
	authorize.searchParams.set('code_challenge', challengeFor(verifier));
	authorize.searchParams.set('code_challenge_method', 'S256');
	// Dev issuer convenience (ignored by real providers): preselect a persona.
	const persona = url.searchParams.get('user');
	if (persona) authorize.searchParams.set('user', persona);
	throw redirect(302, authorize.toString());
};
