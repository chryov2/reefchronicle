import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { problemMessage, unwrap, unwrapOr } from '$lib/server/api';
import { requireUser } from '$lib/server/guard';

export const load: PageServerLoad = async ({ locals, params }) => {
	const api = locals.api;
	const encounter = unwrap(
		await api.GET('/encounters/{id}', { params: { path: { id: params.id } } })
	);
	const [idents, reviews, dive, events, thumb] = await Promise.all([
		api
			.GET('/encounters/{id}/identifications', { params: { path: { id: params.id } } })
			.then((r) => r.data?.items ?? []),
		api
			.GET('/encounters/{id}/reviews', { params: { path: { id: params.id } } })
			.then((r) => r.data?.items ?? []),
		encounter.dive_id
			? api
					.GET('/dives/{id}', { params: { path: { id: encounter.dive_id } } })
					.then((r) => r.data ?? null)
			: Promise.resolve(null),
		api
			.GET('/provenance/{subject_type}/{subject_id}/events', {
				params: { path: { subject_type: 'ENCOUNTER', subject_id: params.id } }
			})
			.then((r) => unwrapOr(r, { items: [] })),
		encounter.thumbnail_key && encounter.media_asset_id
			? api
					.GET('/media-assets/{id}/derivatives/{derivative}/url', {
						params: { path: { id: encounter.media_asset_id, derivative: 'THUMBNAIL' } }
					})
					.then((r) => r.data?.url ?? null)
			: Promise.resolve(null)
	]);
	const current = idents[0] ?? null;
	const taxon = current?.taxon_id
		? await api
				.GET('/taxa/{id}/facts', { params: { path: { id: current.taxon_id } } })
				.then((r) => r.data ?? null)
		: null;
	const inPassport = !!encounter.passport_added_at;
	return {
		encounter,
		identifications: idents,
		reviews,
		dive,
		events: events.items,
		taxon,
		thumbnail_url: thumb,
		inPassport,
		isOwner: locals.user?.id === encounter.owner_user_id
	};
};

export const actions: Actions = {
	passport: async ({ request, locals, params, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const add = form.get('add') === '1';
		const res = add
			? await locals.api.POST('/encounters/{id}/passport', {
					params: { path: { id: params.id } }
				})
			: await locals.api.DELETE('/encounters/{id}/passport', {
					params: { path: { id: params.id } }
				});
		if (!res.response.ok)
			return fail(res.response.status, { error: problemMessage(res.error) });
		return { ok: true };
	},
	review: async ({ request, locals, params, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const to_state = String(form.get('to_state') ?? '');
		const rationale = String(form.get('rationale') ?? '').trim();
		const res = await locals.api.POST('/encounters/{id}/reviews', {
			params: { path: { id: params.id } },
			body: { to_state, rationale: rationale || undefined } as never
		});
		if (!res.response.ok)
			return fail(res.response.status, { error: problemMessage(res.error) });
		return { ok: true };
	}
};
