import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { problemMessage, unwrap } from '$lib/server/api';
import { requireUser } from '$lib/server/guard';

export const load: PageServerLoad = async ({ locals, url }) => {
	requireUser(locals.user, url.pathname);
	const [passport, bucket] = await Promise.all([
		locals.api.GET('/me/passport').then(unwrap),
		locals.api.GET('/me/bucket-list', { params: { query: { limit: 100 } } }).then(unwrap)
	]);
	return { passport, bucket: bucket.items };
};

export const actions: Actions = {
	addBucket: async ({ request, locals, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const label = String(form.get('label') ?? '').trim();
		if (!label) return fail(400, { error: 'Enter a species or group name.' });
		const res = await locals.api.POST('/me/bucket-list', { body: { label } as never });
		if (!res.data) return fail(res.response.status, { error: problemMessage(res.error) });
		return { ok: true };
	},
	removeBucket: async ({ request, locals, url }) => {
		requireUser(locals.user, url.pathname);
		const form = await request.formData();
		const id = String(form.get('id') ?? '');
		const res = await locals.api.DELETE('/me/bucket-list/{id}', { params: { path: { id } } });
		if (!res.response.ok)
			return fail(res.response.status, { error: problemMessage(res.error) });
		return { ok: true };
	}
};
