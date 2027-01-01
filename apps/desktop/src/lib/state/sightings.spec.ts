import { describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({ listMedia: vi.fn(), listEncounters: vi.fn() }));
vi.mock('$lib/api/library', () => api);
vi.mock('$lib/api/client', () => ({ onEvent: () => () => {} }));

import { sightings } from './sightings.svelte';

describe('sightings.refresh', () => {
	it('waits for the newer refresh when it is overtaken', async () => {
		const slow: ((v: unknown) => void)[] = [];
		api.listMedia.mockImplementation(() => new Promise((r) => slow.push(r)));
		api.listEncounters.mockResolvedValue([
			{ id: 'e1', start_s: 0, verification_state: 'AI_UNVERIFIED' }
		]);

		let seen = -1;
		const first = sightings.refresh().then(() => (seen = sightings.pending.length));
		const second = sightings.refresh();
		slow[0]!([{ id: 'm1' }]);
		await Promise.resolve();
		slow[1]!([{ id: 'm1' }]);
		await Promise.all([first, second]);
		expect(seen).toBe(1);
	});

	it('keeps checked sightings in the full list but not in the ones to check', async () => {
		const e = (id: string, start_s: number, verification_state = 'AI_UNVERIFIED') =>
			({ id, start_s, verification_state }) as never;
		api.listMedia.mockResolvedValue([{ id: 'm1' }]);
		api.listEncounters.mockResolvedValue([e('b', 2), e('a', 1), e('c', 3, 'USER_CONFIRMED')]);
		await sightings.refresh();
		expect(sightings.all.map((x) => x.id)).toEqual(['a', 'b', 'c']);
		expect(sightings.pending.map((x) => x.id)).toEqual(['a', 'b']);

		sightings.reviewed(e('a', 1, 'USER_CONFIRMED'));
		expect(sightings.all).toHaveLength(3);
		expect(sightings.pending.map((x) => x.id)).toEqual(['b']);
	});
});
