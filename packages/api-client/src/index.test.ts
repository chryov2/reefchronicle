import { describe, expect, it } from 'vitest';
import { createApiClient, getHealth } from './index';

function fakeFetch(status: number, body: unknown) {
	const calls: string[] = [];
	const fetch = async (input: Request) => {
		calls.push(input.url);
		return new Response(JSON.stringify(body), {
			status,
			headers: { 'Content-Type': 'application/json' }
		});
	};
	return { fetch, calls };
}

describe('getHealth', () => {
	it('calls /health on the configured base URL', async () => {
		const { fetch, calls } = fakeFetch(200, { status: 'ok', version: '1.2.3' });
		const client = createApiClient({ baseUrl: 'http://api.test', fetch });

		await expect(getHealth(client)).resolves.toEqual({ status: 'ok', version: '1.2.3' });
		expect(calls).toEqual(['http://api.test/health']);
	});

	it('rejects on non-2xx responses', async () => {
		const { fetch } = fakeFetch(500, { message: 'boom' });
		const client = createApiClient({ baseUrl: 'http://api.test', fetch });

		await expect(getHealth(client)).rejects.toThrow('HTTP 500');
	});
});
