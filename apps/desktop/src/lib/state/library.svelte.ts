import { SvelteSet } from 'svelte/reactivity';
import type { Dive, MediaAsset } from '@reefchronicle/shared-types';
import * as api from '$lib/api/library';
import { onEvent } from '$lib/api/client';

/** Reactive cache of dives and media. Updated by commands and by host events. */
class LibraryStore {
	dives = $state<Dive[]>([]);
	media = $state<Record<string, MediaAsset>>({});
	divesLoaded = $state(false);
	loadedDiveMedia = new SvelteSet<string>();
	allMediaLoaded = $state(false);
	error = $state<string | null>(null);
	#unlisten: (() => void) | null = null;

	start() {
		if (this.#unlisten) return;
		this.#unlisten = onEvent<MediaAsset>('media:update', (asset) => this.upsertMedia(asset));
		void this.refreshDives();
	}

	stop() {
		this.#unlisten?.();
		this.#unlisten = null;
	}

	async refreshDives() {
		try {
			this.dives = await api.listDives();
			this.divesLoaded = true;
			this.error = null;
		} catch (e) {
			this.error = e instanceof Error ? e.message : String(e);
		}
	}

	dive(id: string): Dive | undefined {
		return this.dives.find((d) => d.id === id);
	}

	async loadDive(id: string): Promise<Dive> {
		const dive = await api.getDive(id);
		this.upsertDive(dive);
		return dive;
	}

	upsertDive(dive: Dive) {
		const i = this.dives.findIndex((d) => d.id === dive.id);
		if (i === -1) this.dives = [dive, ...this.dives];
		else this.dives[i] = dive;
	}

	async createDive(patch = {}) {
		const dive = await api.createDive(patch);
		await this.refreshDives();
		return dive;
	}

	async updateDive(id: string, patch: Parameters<typeof api.updateDive>[1]) {
		const dive = await api.updateDive(id, patch);
		this.upsertDive(dive);
		return dive;
	}

	async deleteDive(id: string) {
		await api.deleteDive(id);
		this.dives = this.dives.filter((d) => d.id !== id);
		for (const m of Object.values(this.media)) {
			if (m.dive_id === id) this.media[m.id] = { ...m, dive_id: null };
		}
	}

	async loadMediaForDive(diveId: string) {
		const list = await api.listMedia(diveId);
		for (const m of list) this.media[m.id] = m;
		this.loadedDiveMedia.add(diveId);
		return list;
	}

	async loadAllMedia() {
		const list = await api.listMedia(null);
		for (const m of list) this.media[m.id] = m;
		this.allMediaLoaded = true;
		return list;
	}

	async loadMedia(id: string) {
		const m = await api.getMedia(id);
		this.media[id] = m;
		return m;
	}

	mediaForDive(diveId: string): MediaAsset[] {
		return Object.values(this.media)
			.filter((m) => m.dive_id === diveId)
			.sort((a, b) =>
				(a.recorded_at ?? a.imported_at).localeCompare(b.recorded_at ?? b.imported_at)
			);
	}

	allMedia(): MediaAsset[] {
		return Object.values(this.media).sort((a, b) => b.imported_at.localeCompare(a.imported_at));
	}

	upsertMedia(asset: MediaAsset) {
		this.media[asset.id] = asset;
	}

	removeMediaLocal(id: string) {
		const next = { ...this.media };
		delete next[id];
		this.media = next;
	}

	async importFiles(paths: string[], diveId: string | null) {
		const outcomes = await api.importMedia(paths, diveId);
		for (const o of outcomes) if (o.asset) this.media[o.asset.id] = o.asset;
		await this.refreshDives();
		return outcomes;
	}
}

export const library = new LibraryStore();
