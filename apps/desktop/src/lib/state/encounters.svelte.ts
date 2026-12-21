import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import type { Encounter, TrackGeometry, VideoTrack } from '@reefchronicle/shared-types';
import * as api from '$lib/api/library';
import { onEvent } from '$lib/api/client';

export type OverlayMode = 'outline' | 'fill' | 'spotlight' | 'bbox' | 'none';
export const OVERLAY_MODES: { value: OverlayMode; label: string }[] = [
	{ value: 'outline', label: 'Outline' },
	{ value: 'fill', label: 'Translucent fill' },
	{ value: 'spotlight', label: 'Spotlight' },
	{ value: 'bbox', label: 'Bounding box' },
	{ value: 'none', label: 'No overlay' }
];

/** Encounters, tracks and lazily loaded geometry for the media currently open. */
class EncounterStore {
	mediaId = $state<string | null>(null);
	encounters = $state<Encounter[]>([]);
	tracks = $state<VideoTrack[]>([]);
	geometries = new SvelteMap<string, TrackGeometry>();
	loading = $state(false);
	selectedId = $state<string | null>(null);
	overlayMode = $state<OverlayMode>('outline');
	showAll = $state(true);
	/** Name chips on the video: every outline, or only the selected / hovered one. */
	labels = $state<'all' | 'selected'>('all');
	hiddenCategories = new SvelteSet<string>();
	#unlisten: (() => void) | null = null;
	#loadingGeometry = new Set<string>();

	selected = $derived(this.encounters.find((e) => e.id === this.selectedId) ?? null);
	categories = $derived([...new Set(this.encounters.map((e) => e.category))].sort());
	visible = $derived(
		this.encounters.filter(
			(e) => e.verification_state !== 'REJECTED' && !this.hiddenCategories.has(e.category)
		)
	);

	start() {
		if (this.#unlisten) return;
		this.#unlisten = onEvent<{ media_asset_id?: string | null }>('analysis:update', (p) => {
			if (p.media_asset_id && p.media_asset_id === this.mediaId) void this.load(this.mediaId);
		});
	}

	stop() {
		this.#unlisten?.();
		this.#unlisten = null;
	}

	async load(mediaId: string | null) {
		if (mediaId !== this.mediaId) {
			this.encounters = [];
			this.tracks = [];
			this.geometries.clear();
			this.selectedId = null;
			this.hiddenCategories.clear();
		}
		this.mediaId = mediaId;
		if (!mediaId) return;
		this.loading = true;
		try {
			const [encounters, tracks] = await Promise.all([
				api.listEncounters(mediaId),
				api.listTracks(mediaId)
			]);
			if (this.mediaId !== mediaId) return;
			this.encounters = encounters;
			this.tracks = tracks;
			for (const t of tracks) void this.ensureGeometry(t.id);
		} finally {
			this.loading = false;
		}
	}

	trackFor(encounter: Encounter): VideoTrack | undefined {
		return (
			this.tracks.find((t) => t.id === encounter.primary_track_id) ??
			this.tracks.find((t) => t.encounter_id === encounter.id)
		);
	}

	async ensureGeometry(trackId: string) {
		if (this.geometries.has(trackId) || this.#loadingGeometry.has(trackId)) return;
		this.#loadingGeometry.add(trackId);
		try {
			const g = await api.trackGeometry(trackId);
			this.geometries.set(trackId, g);
		} catch {
			/* geometry file missing: drawn as bbox-only from the track record */
		} finally {
			this.#loadingGeometry.delete(trackId);
		}
	}

	upsert(e: Encounter) {
		const i = this.encounters.findIndex((x) => x.id === e.id);
		if (i === -1)
			this.encounters = [...this.encounters, e].sort((a, b) => a.start_s - b.start_s);
		else this.encounters[i] = e;
	}

	remove(id: string) {
		this.encounters = this.encounters.filter((e) => e.id !== id);
		if (this.selectedId === id) this.selectedId = null;
	}

	toggleCategory(category: string) {
		if (this.hiddenCategories.has(category)) this.hiddenCategories.delete(category);
		else this.hiddenCategories.add(category);
	}

	/** Encounter active at a time (for the player readout). */
	activeAt(t: number): Encounter[] {
		return this.visible.filter((e) => t >= e.start_s - 0.5 && t <= e.end_s + 0.5);
	}
}

export const encounters = new EncounterStore();

/** Stable, legible color per category (used by markers and overlays). */
export function categoryColor(category: string): string {
	const palette = [
		'#3fb3ad',
		'#3f9ae6',
		'#f58b78',
		'#8fe3cf',
		'#e4a21b',
		'#b58cf0',
		'#4cc38a',
		'#f0b43c',
		'#7dbcf0',
		'#ef6f5a'
	];
	let h = 0;
	for (const ch of category) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
	return palette[h % palette.length]!;
}
