import type { PageServerLoad } from './$types';
import { unwrap, unwrapOr } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, params }) => {
	const facts = unwrap(
		await locals.api.GET('/taxa/{id}/facts', { params: { path: { id: params.id } } })
	);
	const encounters = locals.user
		? await locals.api
				.GET('/encounters', { params: { query: { limit: 12, mine: true } } })
				.then((r) => unwrapOr(r, { items: [] }))
		: { items: [] };
	return { facts, encounters: encounters.items };
};
