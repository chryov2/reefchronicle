import type { PageServerLoad } from './$types';
import { unwrap, unwrapOr } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, params }) => {
	const api = locals.api;
	const project = unwrap(
		await api.GET('/projects/{id}', { params: { path: { id: params.id } } })
	);
	const [org, impact, plots, entities, sites] = await Promise.all([
		api
			.GET('/organizations/{id}', { params: { path: { id: project.org_id } } })
			.then((r) => r.data ?? null),
		api
			.GET('/projects/{id}/impact', { params: { path: { id: params.id } } })
			.then((r) => r.data ?? null),
		api
			.GET('/projects/{id}/plots', {
				params: { path: { id: params.id }, query: { limit: 50 } }
			})
			.then((r) => unwrapOr(r, { items: [] })),
		api
			.GET('/reef-entities', { params: { query: { project_id: params.id, limit: 50 } } })
			.then((r) => unwrapOr(r, { items: [] })),
		api
			.GET('/sites', { params: { query: { org_id: project.org_id, limit: 50 } } })
			.then((r) => unwrapOr(r, { items: [] }))
	]);
	return {
		project,
		org,
		impact,
		plots: plots.items,
		entities: entities.items,
		sites: sites.items
	};
};
