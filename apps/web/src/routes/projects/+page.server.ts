import type { PageServerLoad } from './$types';
import { unwrap } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, url }) => {
	const cursor = url.searchParams.get('cursor') ?? undefined;
	const page = unwrap(
		await locals.api.GET('/projects', { params: { query: { limit: 24, cursor } } })
	);
	const orgs = await Promise.all(
		[...new Set(page.items.map((p) => p.org_id))].map((id) =>
			locals.api
				.GET('/organizations/{id}', { params: { path: { id } } })
				.then((r) => r.data ?? null)
		)
	);
	return {
		projects: page.items,
		nextCursor: page.next_cursor ?? null,
		orgs: orgs.filter(Boolean)
	};
};
