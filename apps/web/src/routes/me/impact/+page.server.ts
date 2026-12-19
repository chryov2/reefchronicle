import type { PageServerLoad } from './$types';
import { unwrap } from '$lib/server/api';
import { requireUser } from '$lib/server/guard';

export const load: PageServerLoad = async ({ locals, url }) => {
	requireUser(locals.user, url.pathname);
	const [impact, contributions] = await Promise.all([
		locals.api.GET('/me/impact').then(unwrap),
		locals.api
			.GET('/contributions', { params: { query: { mine: true, limit: 50 } } })
			.then(unwrap)
	]);
	return { impact, contributions: contributions.items };
};
