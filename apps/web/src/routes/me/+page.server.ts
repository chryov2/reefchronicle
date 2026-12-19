import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { problemMessage, unwrap } from '$lib/server/api';
import { requireUser } from '$lib/server/guard';
import { readSession, writeSession } from '$lib/server/session';

export const load: PageServerLoad = async ({ locals, url }) => {
	requireUser(locals.user, url.pathname);
	const me = unwrap(await locals.api.GET('/me'));
	const dives = unwrap(
		await locals.api.GET('/dives', { params: { query: { mine: true, limit: 5 } } })
	);
	return { me, recentDives: dives.items };
};

export const actions: Actions = {
	profile: async ({ request, locals, cookies, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const display_name = String(form.get('display_name') ?? '').trim();
		const profile_visibility = String(form.get('profile_visibility') ?? 'PRIVATE');
		const version = Number(form.get('version'));
		if (display_name.length < 2)
			return fail(400, { error: 'Display name must have at least 2 characters.' });
		const res = await locals.api.PATCH('/me', {
			body: { display_name, profile_visibility, version } as never
		});
		if (!res.data) return fail(res.response.status, { error: problemMessage(res.error) });
		const session = readSession(cookies);
		if (session) {
			writeSession(cookies, {
				...session,
				user: { ...session.user, display_name: res.data.display_name }
			});
		}
		return { ok: true };
	}
};
