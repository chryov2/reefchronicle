import { ApiError, createApi, describeError, unwrap } from '../lib/api';

function mockFetch(handler: (req: Request) => Response | Promise<Response>) {
	const seen: Request[] = [];
	const impl = jest.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
		const req = input instanceof Request ? input : new Request(String(input), init);
		seen.push(req);
		return handler(req);
	});
	(globalThis as { fetch: typeof fetch }).fetch = impl as unknown as typeof fetch;
	return seen;
}

describe('API client wrapper', () => {
	const realFetch = globalThis.fetch;
	afterEach(() => {
		globalThis.fetch = realFetch;
	});

	it('injects the bearer token and unwraps data', async () => {
		const seen = mockFetch(
			() =>
				new Response(
					JSON.stringify({
						id: 'u1',
						display_name: 'Dana',
						global_role: 'USER',
						profile_visibility: 'PRIVATE',
						memberships: []
					}),
					{
						status: 200,
						headers: { 'Content-Type': 'application/json' }
					}
				)
		);
		const api = createApi(async () => 'secret', 'http://api.test');
		const me = await unwrap(api.GET('/me'));
		expect(me.display_name).toBe('Dana');
		expect(seen[0]!.url).toBe('http://api.test/me');
		expect(seen[0]!.headers.get('Authorization')).toBe('Bearer secret');
	});

	it('omits the header when signed out and maps RFC 9457 problems to ApiError', async () => {
		const seen = mockFetch(
			() =>
				new Response(
					JSON.stringify({
						type: 'about:blank',
						title: 'Version conflict',
						status: 409,
						detail: 'dive changed',
						current: { version: 4 }
					}),
					{ status: 409, headers: { 'Content-Type': 'application/problem+json' } }
				)
		);
		const api = createApi(async () => null, 'http://api.test');
		const err = await unwrap(
			api.PATCH('/dives/{id}', {
				params: { path: { id: 'd1' } },
				body: { version: 3 } as never
			})
		).catch((e) => e);
		expect(seen[0]!.headers.get('Authorization')).toBeNull();
		expect(err).toBeInstanceOf(ApiError);
		expect(err.isConflict).toBe(true);
		expect(err.current).toEqual({ version: 4 });
		expect(describeError(err)).toBe('dive changed');
	});

	it('treats network failures as offline', async () => {
		mockFetch(() => {
			throw new TypeError('Network request failed');
		});
		const api = createApi(async () => null, 'http://api.test');
		const err = await unwrap(api.GET('/me')).catch((e) => e);
		expect(err).toBeInstanceOf(ApiError);
		expect(err.isOffline).toBe(true);
		expect(describeError(err)).toBe('You appear to be offline.');
		expect(describeError(new ApiError(401, { title: 'Unauthorized' }))).toBe(
			'Please sign in again.'
		);
	});
});
