import { redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { safeReturnTo } from '$lib/server/pkce';
import { issuerUrl } from '$lib/server/oidc';

export const load: PageServerLoad = async ({ locals, url }) => {
	const returnTo = safeReturnTo(url.searchParams.get('return_to'));
	if (locals.user) throw redirect(303, returnTo);
	const issuer = issuerUrl();
	return { returnTo, issuer, devIssuer: issuer.endsWith('/dev/oidc') };
};
