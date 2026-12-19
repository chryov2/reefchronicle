import type { PageServerLoad } from './$types';
import { unwrap } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, url }) => {
	const q = url.searchParams.get('q')?.trim() || undefined;
	const page = unwrap(await locals.api.GET('/sites', { params: { query: { q, limit: 200 } } }));
	return { sites: page.items, q: q ?? '', focus: url.searchParams.get('focus') };
};
