import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { problemMessage, unwrap, unwrapOr } from '$lib/server/api';
import { requireUser } from '$lib/server/guard';

export const load: PageServerLoad = async ({ locals, params, url }) => {
	requireUser(locals.user, url.pathname);
	const api = locals.api;
	const history = unwrap(
		await api.GET('/reef-entities/{id}/history', { params: { path: { id: params.id } } })
	);
	const taxon = history.entity.taxon_id
		? await api
				.GET('/taxa/{id}', { params: { path: { id: history.entity.taxon_id } } })
				.then((r) => r.data ?? null)
		: null;
	const plot = history.entity.plot_id
		? await api
				.GET('/plots/{id}', { params: { path: { id: history.entity.plot_id } } })
				.then((r) => r.data ?? null)
		: null;
	// Signed thumbnails for observations that shared one.
	const observations = await Promise.all(
		history.observations.map(async (h) => {
			const o = h.observation;
			const url =
				o.thumbnail_key && o.media_asset_id
					? await api
							.GET('/media-assets/{id}/derivatives/{derivative}/url', {
								params: { path: { id: o.media_asset_id, derivative: 'THUMBNAIL' } }
							})
							.then((r) => r.data?.url ?? null)
					: null;
			const proposals = await api
				.GET('/observations/{id}/match-proposals', { params: { path: { id: o.id } } })
				.then((r) => unwrapOr(r, { items: [] }));
			return { ...h, thumbnail_url: url, proposals: proposals.items };
		})
	);
	const left = url.searchParams.get('left') ?? observations[0]?.observation.id ?? null;
	const right =
		url.searchParams.get('right') ??
		observations[observations.length - 1]?.observation.id ??
		null;
	return { history, observations, taxon, plot, left, right };
};

export const actions: Actions = {
	review: async ({ request, locals, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const to_state = String(form.get('to_state') ?? '');
		const rationale = String(form.get('rationale') ?? '').trim();
		const observation = String(form.get('observation_id') ?? '');
		const res = await locals.api.POST('/observations/{id}/reviews', {
			params: { path: { id: observation } },
			body: { to_state, rationale: rationale || undefined } as never
		});
		if (!res.response.ok)
			return fail(res.response.status, { error: problemMessage(res.error) });
		return { ok: true };
	}
};
