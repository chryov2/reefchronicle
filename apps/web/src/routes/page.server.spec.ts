import { describe, expect, it } from 'vitest';
import { load } from './+page.server';

type LoadEvent = Parameters<typeof load>[0];

function eventWithFetch(fetch: (input: Request) => Promise<Response>): LoadEvent {
	return { fetch } as unknown as LoadEvent;
}

describe('home page load', () => {
	it('reports the API version when /health succeeds', async () => {
		const result = await load(
			eventWithFetch(async () => Response.json({ status: 'ok', version: '0.1.0' }))
		);
		expect(result).toEqual({ api: { reachable: true, version: '0.1.0' } });
	});

	it('reports the API as unreachable when the request fails', async () => {
		const result = await load(
			eventWithFetch(async () => {
				throw new TypeError('fetch failed');
			})
		);
		expect(result).toEqual({ api: { reachable: false } });
	});
});
