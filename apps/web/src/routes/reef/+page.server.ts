import type { PageServerLoad } from './$types';
import { unwrapOr } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, url }) => {
	const cursor = url.searchParams.get('cursor') ?? undefined;
	const project_id = url.searchParams.get('project_id') ?? undefined;
	const code = url.searchParams.get('code')?.trim() || undefined;
	if (!locals.user)
		return { entities: [], nextCursor: null, projects: [], code: code ?? '', anonymous: true };
	const [page, projects] = await Promise.all([
		locals.api
			.GET('/reef-entities', { params: { query: { limit: 48, cursor, project_id, code } } })
			.then((r) => unwrapOr(r, { items: [] })),
		locals.api
			.GET('/projects', { params: { query: { limit: 50 } } })
			.then((r) => unwrapOr(r, { items: [] }))
	]);
	return {
		entities: page.items,
		nextCursor: page.next_cursor ?? null,
		projects: projects.items,
		code: code ?? '',
		anonymous: false
	};
};
