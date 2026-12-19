import createClient, { type Client, type ClientOptions } from 'openapi-fetch';
import type { components, paths } from './schema';

export type { components, paths };
export type Health = components['schemas']['Health'];
export type Readiness = components['schemas']['Readiness'];
export type ApiClient = Client<paths>;

export interface ApiClientOptions {
	baseUrl: string;
	/** Custom fetch, e.g. SvelteKit's `load` fetch. Defaults to globalThis.fetch. */
	fetch?: ClientOptions['fetch'];
	/** Default headers sent with every request (e.g. a bearer token held server-side). */
	headers?: ClientOptions['headers'];
}

export function createApiClient({ baseUrl, fetch, headers }: ApiClientOptions): ApiClient {
	return createClient<paths>({ baseUrl, fetch, headers });
}

/** Convenience: a client that authenticates every request with a bearer token. */
export function createAuthenticatedClient(
	options: ApiClientOptions & { accessToken: string | null | undefined }
): ApiClient {
	const { accessToken, headers, ...rest } = options;
	return createApiClient({
		...rest,
		headers: accessToken
			? { ...(headers as object), Authorization: `Bearer ${accessToken}` }
			: headers
	});
}

/** Liveness probe. Rejects on network failure or a non-2xx response. */
export async function getHealth(client: ApiClient): Promise<Health> {
	const { data, response } = await client.GET('/health');
	if (!data) {
		throw new Error(`GET /health failed with HTTP ${response.status}`);
	}
	return data;
}
