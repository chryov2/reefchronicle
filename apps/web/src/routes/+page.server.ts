import type { PageServerLoad } from './$types';
import { unwrapOr } from '$lib/server/api';

/** Landing page: public highlights only; everything degrades gracefully if the API is down. */
export const load: PageServerLoad = async ({ locals }) => {
	const api = locals.api;
	try {
		const [projects, sites, encounters, health] = await Promise.all([
			api
				.GET('/projects', { params: { query: { limit: 3 } } })
				.then((r) => unwrapOr(r, { items: [] })),
			api
				.GET('/sites', { params: { query: { limit: 6 } } })
				.then((r) => unwrapOr(r, { items: [] })),
			api
				.GET('/encounters', { params: { query: { limit: 6 } } })
				.then((r) => unwrapOr(r, { items: [] })),
			api.GET('/health').then((r) => r.data ?? null)
		]);
		return {
			apiReachable: !!health,
			apiVersion: health?.version ?? null,
			projects: projects.items,
			sites: sites.items,
			encounters: encounters.items
		};
	} catch {
		return { apiReachable: false, apiVersion: null, projects: [], sites: [], encounters: [] };
	}
};
