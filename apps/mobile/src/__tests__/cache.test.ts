import { MemoryStorage, MutationQueue, ResponseCache } from '../lib/cache';
import { ApiError } from '../lib/api';
import { isTransientError, replayRequest } from '../hooks/useMutation';

describe('ResponseCache (stale-while-revalidate)', () => {
	it('stores, serves stale data first and refreshes', async () => {
		let now = 1000;
		const cache = new ResponseCache(new MemoryStorage(), () => now);
		const first = await cache.swr('dives', async () => ['a']);
		expect(first).toEqual({ value: ['a'], stale: false, storedAt: 1000 });

		now = 5000;
		const stale: unknown[] = [];
		const second = await cache.swr('dives', async () => ['a', 'b'], {
			onStale: (v) => stale.push(v)
		});
		expect(stale).toEqual([['a']]);
		expect(second.value).toEqual(['a', 'b']);
		expect(second.stale).toBe(false);
	});

	it('skips the network when fresh and falls back to cache on failure', async () => {
		let now = 0;
		const cache = new ResponseCache(new MemoryStorage(), () => now);
		await cache.set('k', 1);
		const fetcher = jest.fn(async () => 2);
		now = 500;
		expect((await cache.swr('k', fetcher, { maxAgeMs: 1000 })).value).toBe(1);
		expect(fetcher).not.toHaveBeenCalled();

		now = 5000;
		const failing = await cache.swr('k', async () => {
			throw new Error('offline');
		});
		expect(failing).toEqual({ value: 1, stale: true, storedAt: 0 });
		await expect(
			cache.swr('missing', async () => Promise.reject(new Error('x')))
		).rejects.toThrow('x');
	});

	it('serves cache without fetching when known offline, and invalidates by prefix', async () => {
		const cache = new ResponseCache(new MemoryStorage());
		await cache.set('u1:dive:1', 'one');
		await cache.set('u1:dive:2', 'two');
		await cache.set('u1:sites', 's');
		const fetcher = jest.fn(async () => 'net');
		expect((await cache.swr('u1:dive:1', fetcher, { online: false })).stale).toBe(true);
		expect(fetcher).not.toHaveBeenCalled();
		expect(await cache.invalidate('u1:dive')).toBe(2);
		expect(await cache.get('u1:dive:1')).toBeNull();
		expect(await cache.get('u1:sites')).not.toBeNull();
	});
});

describe('MutationQueue', () => {
	it('replays in order, stops on transient errors and drops permanent rejections', async () => {
		const q = new MutationQueue(new MemoryStorage(), () => 1);
		await q.enqueue('request', { n: 1 }, 'a');
		await q.enqueue('request', { n: 2 }, 'b');
		await q.enqueue('request', { n: 3 }, 'c');
		const seen: string[] = [];
		const r1 = await q.replay(async (m) => {
			seen.push(m.id);
			if (m.id === 'b') throw new ApiError(409, { title: 'Conflict' });
			if (m.id === 'c') throw new ApiError(0, { title: 'Offline' });
		}, isTransientError);
		expect(seen).toEqual(['a', 'b', 'c']);
		expect(r1.applied).toEqual(['a']);
		expect(r1.rejected.map((x) => x.id)).toEqual(['b']);
		expect(r1.remaining).toBe(1);
		const left = await q.list();
		expect(left[0]).toMatchObject({ id: 'c', attempts: 1 });

		const r2 = await q.replay(async () => {}, isTransientError);
		expect(r2).toEqual({ applied: ['c'], rejected: [], remaining: 0 });
	});

	it('replayRequest sends JSON with the bearer token and maps problems', async () => {
		const calls: { url: string; init: RequestInit }[] = [];
		const ok = (async (url: string, init: RequestInit) => {
			calls.push({ url, init });
			return new Response(null, { status: 200 });
		}) as unknown as typeof fetch;
		await replayRequest(
			async () => 'tok',
			{
				id: 'x',
				kind: 'request',
				queuedAt: 0,
				attempts: 0,
				payload: { method: 'PATCH', path: '/dives/1', body: { version: 3 } }
			},
			ok,
			'http://api'
		);
		expect(calls[0]!.url).toBe('http://api/dives/1');
		expect((calls[0]!.init.headers as Record<string, string>).Authorization).toBe('Bearer tok');
		expect(calls[0]!.init.body).toBe('{"version":3}');

		const conflict = (async () =>
			new Response(
				JSON.stringify({ title: 'Version conflict', status: 409, detail: 'stale' }),
				{ status: 409 }
			)) as unknown as typeof fetch;
		await expect(
			replayRequest(
				async () => null,
				{
					id: 'y',
					kind: 'request',
					queuedAt: 0,
					attempts: 0,
					payload: { method: 'PATCH', path: '/dives/1' }
				},
				conflict,
				'http://api'
			)
		).rejects.toMatchObject({ status: 409, detail: 'stale' });

		const down = (async () => {
			throw new TypeError('Network request failed');
		}) as unknown as typeof fetch;
		const err = await replayRequest(
			async () => null,
			{
				id: 'z',
				kind: 'request',
				queuedAt: 0,
				attempts: 0,
				payload: { method: 'POST', path: '/x' }
			},
			down,
			'http://api'
		).catch((e) => e);
		expect(err).toBeInstanceOf(ApiError);
		expect(isTransientError(err)).toBe(true);
		expect(isTransientError(new ApiError(400, {}))).toBe(false);
		expect(isTransientError(new ApiError(503, {}))).toBe(true);
	});
});
