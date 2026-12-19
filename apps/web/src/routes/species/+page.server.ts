import type { PageServerLoad } from './$types';
import { unwrap } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, url }) => {
	const q = url.searchParams.get('q')?.trim() || undefined;
	const cursor = url.searchParams.get('cursor') ?? undefined;
	const page = unwrap(
		await locals.api.GET('/taxa', { params: { query: { q, limit: 48, cursor } } })
	);
	return { taxa: page.items, nextCursor: page.next_cursor ?? null, q: q ?? '' };
};
