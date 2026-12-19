import { error } from '@sveltejs/kit';
import { createApiClient, type ApiClient } from '@reefchronicle/api-client';
import { apiBaseUrl } from './oidc';

/** Typed client for one request. The bearer token never reaches the browser. */
export function apiFor(fetchFn: typeof fetch, accessToken?: string | null): ApiClient {
	const authed: typeof fetch = (input, init) => {
		const headers = new Headers(init?.headers);
		if (accessToken) headers.set('authorization', `Bearer ${accessToken}`);
		headers.set('accept', 'application/json');
		return fetchFn(input, { ...init, headers });
	};
	return createApiClient({ baseUrl: apiBaseUrl(), fetch: authed });
}

export interface Problem {
	type?: string;
	title?: string;
	status?: number;
	detail?: string;
	errors?: { field: string; message: string }[];
}

/** Turns an openapi-fetch result into data or a SvelteKit error with the API's problem detail. */
export function unwrap<T>(result: { data?: T; error?: unknown; response: Response }): T {
	if (result.data !== undefined && result.response.ok) return result.data;
	const problem = (result.error ?? {}) as Problem;
	const status = result.response.status || 500;
	throw error(
		status,
		problem.detail || problem.title || `API request failed (HTTP ${status})`
	);
}

/** Like `unwrap`, but returns `fallback` instead of throwing for the given statuses. */
export function unwrapOr<T>(
	result: { data?: T; error?: unknown; response: Response },
	fallback: T,
	statuses: number[] = [401, 403, 404]
): T {
	if (result.data !== undefined && result.response.ok) return result.data;
	if (statuses.includes(result.response.status)) return fallback;
	return unwrap(result);
}

export function problemMessage(err: unknown, fallback = 'Request failed'): string {
	const p = (err ?? {}) as Problem;
	if (p.errors?.length) return p.errors.map((e) => `${e.field}: ${e.message}`).join('; ');
	return p.detail || p.title || fallback;
}

export interface Page<T> {
	items: T[];
	next_cursor?: string | null;
}
