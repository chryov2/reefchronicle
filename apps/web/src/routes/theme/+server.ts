import { redirect } from '@sveltejs/kit';
import type { RequestHandler } from './$types';
import { THEME_COOKIE } from '$lib/server/session';
import { safeReturnTo } from '$lib/server/pkce';

/** Theme preference is a plain cookie (no personal data). */
export const POST: RequestHandler = async ({ request, cookies }) => {
	const form = await request.formData();
	const theme = String(form.get('theme') ?? '');
	if (theme === 'reef-dark' || theme === 'reef-light') {
		cookies.set(THEME_COOKIE, theme, {
			path: '/',
			maxAge: 60 * 60 * 24 * 365,
			sameSite: 'lax'
		});
	} else {
		cookies.delete(THEME_COOKIE, { path: '/' });
	}
	throw redirect(303, safeReturnTo(String(form.get('return_to') ?? '/')));
};
