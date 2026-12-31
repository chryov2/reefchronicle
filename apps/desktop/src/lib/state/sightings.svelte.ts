import type { Encounter } from '@reefchronicle/shared-types';
import * as api from '$lib/api/library';
import { onEvent } from '$lib/api/client';

/** Unverified sightings from every clip, newest clip first, for the Sightings screen. */
class SightingStore {
	pending = $state<Encounter[]>([]);
	loaded = $state(false);
	error = $state<string | null>(null);
	#unlisten: (() => void) | null = null;
	#run = 0;
	#latest: Promise<void> = Promise.resolve();

	start() {
		if (this.#unlisten) return;
		this.#unlisten = onEvent('analysis:update', () => void this.refresh());
		void this.refresh();
	}

	stop() {
		this.#unlisten?.();
		this.#unlisten = null;
	}

	/** Resolves once the newest refresh is done, even when this call was overtaken. */
	refresh(): Promise<void> {
		return (this.#latest = this.#load(++this.#run));
	}

	async #load(run: number): Promise<void> {
		try {
			const media = await api.listMedia();
			const lists = await Promise.all(media.map((m) => api.listEncounters(m.id)));
			if (run !== this.#run) return this.#latest;
			this.pending = lists.flatMap((l) =>
				l
					.filter((e) => e.verification_state === 'AI_UNVERIFIED')
					.sort((a, b) => a.start_s - b.start_s)
			);
			this.loaded = true;
			this.error = null;
		} catch (e) {
			if (run !== this.#run) return this.#latest;
			this.error = e instanceof Error ? e.message : String(e);
		}
	}

	/** Call after a review so the count is right without reading everything again. */
	reviewed(e: Encounter) {
		if (e.verification_state !== 'AI_UNVERIFIED')
			this.pending = this.pending.filter((x) => x.id !== e.id);
	}
}

export const sightings = new SightingStore();
