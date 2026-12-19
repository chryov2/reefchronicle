import type { PageServerLoad } from './$types';
import { unwrap } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, url }) => {
	const mine = url.searchParams.get('mine') === '1' && !!locals.user;
	const cursor = url.searchParams.get('cursor') ?? undefined;
	const page = unwrap(
		await locals.api.GET('/dives', {
			params: { query: { mine: mine || undefined, limit: 24, cursor } }
		})
	);
	return { dives: page.items, nextCursor: page.next_cursor ?? null, mine };
};
