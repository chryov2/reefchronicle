import type { PageServerLoad } from './$types';
import { unwrap, unwrapOr } from '$lib/server/api';
import { hasRole } from '$lib/server/guard';

export const load: PageServerLoad = async ({ locals, params }) => {
	const api = locals.api;
	const org = unwrap(
		await api.GET('/organizations/by-slug/{slug}', { params: { path: { slug: params.slug } } })
	);
	const member = locals.user?.memberships.some((m) => m.org_id === org.id) ?? false;
	const admin = hasRole(locals.user, ['ORG_ADMIN', 'RESEARCHER', 'REVIEWER'], org.id);
	const [projects, members, contributions] = await Promise.all([
		api
			.GET('/projects', { params: { query: { org_id: org.id, limit: 50 } } })
			.then((r) => unwrapOr(r, { items: [] })),
		member
			? api
					.GET('/organizations/{org_id}/members', {
						params: { path: { org_id: org.id }, query: { limit: 100 } }
					})
					.then((r) => unwrapOr(r, { items: [] }))
			: Promise.resolve({ items: [] }),
		admin
			? api
					.GET('/contributions', {
						params: { query: { status: 'UNDER_REVIEW', limit: 50 } }
					})
					.then((r) => unwrapOr(r, { items: [] }))
			: Promise.resolve({ items: [] })
	]);
	const memberUsers = await Promise.all(
		members.items.map(async (m) => ({
			...m,
			user: await api
				.GET('/users/{id}', { params: { path: { id: m.user_id } } })
				.then((r) => r.data ?? null)
		}))
	);
	return {
		org,
		member,
		admin,
		projects: projects.items,
		members: memberUsers,
		pending: contributions.items.filter((c) => c.org_id === org.id)
	};
};
