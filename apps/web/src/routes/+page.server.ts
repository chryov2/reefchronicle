import { env } from '$env/dynamic/private';
import { createApiClient, getHealth } from '@reefchronicle/api-client';
import type { PageServerLoad } from './$types';

// Phase 0: show backend reachability. Fetched server-side, so no CORS is required.
export const load: PageServerLoad = async ({ fetch }) => {
	const client = createApiClient({ baseUrl: env.API_BASE_URL || 'http://localhost:8080', fetch });
	try {
		const health = await getHealth(client);
		return { api: { reachable: true as const, version: health.version } };
	} catch {
		return { api: { reachable: false as const } };
	}
};
