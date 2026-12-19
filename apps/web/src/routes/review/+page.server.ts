import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { problemMessage, unwrapOr } from '$lib/server/api';
import { REVIEW_ROLES, hasRole, requireUser } from '$lib/server/guard';

export const load: PageServerLoad = async ({ locals, url }) => {
	const user = requireUser(locals.user, url.pathname);
	if (!hasRole(user, REVIEW_ROLES)) throw redirect(303, '/me');
	const api = locals.api;
	const [proposals, encounters, observations] = await Promise.all([
		api
			.GET('/match-proposals', { params: { query: { status: 'UNVERIFIED', limit: 50 } } })
			.then((r) => unwrapOr(r, { items: [] })),
		api
			.GET('/encounters', {
				params: { query: { verification_state: 'AI_UNVERIFIED', limit: 50 } }
			})
			.then((r) => unwrapOr(r, { items: [] })),
		api
			.GET('/observations', {
				params: { query: { verification_state: 'AI_UNVERIFIED', limit: 50 } }
			})
			.then((r) => unwrapOr(r, { items: [] }))
	]);
	const entities = await Promise.all(
		[...new Set(proposals.items.map((p) => p.candidate_entity_id))].map((id) =>
			api.GET('/reef-entities/{id}', { params: { path: { id } } }).then((r) => r.data ?? null)
		)
	);
	const idents = await Promise.all(
		encounters.items.map((e) =>
			api
				.GET('/encounters/{id}/identifications', { params: { path: { id: e.id } } })
				.then((r) => r.data?.items?.[0] ?? null)
		)
	);
	return {
		proposals: proposals.items,
		entities: entities.filter(Boolean),
		encounters: encounters.items.map((e, i) => ({ ...e, identification: idents[i] })),
		observations: observations.items
	};
};

export const actions: Actions = {
	decide: async ({ request, locals, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const id = String(form.get('id') ?? '');
		const decision = String(form.get('decision') ?? '');
		const rationale = String(form.get('rationale') ?? '').trim();
		const res = await locals.api.POST('/match-proposals/{id}/decision', {
			params: { path: { id } },
			body: { decision, rationale: rationale || undefined } as never
		});
		if (!res.response.ok)
			return fail(res.response.status, { error: problemMessage(res.error) });
		return { ok: true };
	},
	reviewEncounter: async ({ request, locals, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const id = String(form.get('id') ?? '');
		const to_state = String(form.get('to_state') ?? '');
		const rationale = String(form.get('rationale') ?? '').trim();
		const res = await locals.api.POST('/encounters/{id}/reviews', {
			params: { path: { id } },
			body: { to_state, rationale: rationale || undefined } as never
		});
		if (!res.response.ok)
			return fail(res.response.status, { error: problemMessage(res.error) });
		return { ok: true };
	}
};
