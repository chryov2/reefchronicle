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
});
