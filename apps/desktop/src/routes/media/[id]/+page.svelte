<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';
	import type { VideoTelemetryProfile } from '@reefchronicle/shared-types';
	import { sampleAt } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import VideoPlayer from '$lib/components/VideoPlayer.svelte';
	import Timeline from '$lib/components/Timeline.svelte';
	import MediaInspector from '$lib/components/MediaInspector.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import DepthProfile from '$lib/components/DepthProfile.svelte';
	import OverlayLayer from '$lib/components/OverlayLayer.svelte';
	import EncounterList from '$lib/components/EncounterList.svelte';
	import EncounterInspector from '$lib/components/EncounterInspector.svelte';
	import AnalysisControls from '$lib/components/AnalysisControls.svelte';
	import { library } from '$lib/state/library.svelte';
	import { jobs, stageLabel } from '$lib/state/jobs.svelte';
	import { encounters, categoryColor } from '$lib/state/encounters.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import {
		fileUrl,
		playbackSource,
		mediaTelemetry,
		setTelemetryAlignment,
		suggestTelemetryAlignment,
		trackObject,
		mediaColorLevels,
		markFrame,
		listMediaNotes,
		type MediaNote
	} from '$lib/api/library';
	import AnnotateDialog from '$lib/components/AnnotateDialog.svelte';
	import NotesPanel from '$lib/components/NotesPanel.svelte';
	import type { ColorLevels } from '$lib/colorCorrection';

	const id = $derived(page.params.id ?? '');
	let loadError = $state<string | null>(null);
	let player = $state<VideoPlayer | null>(null);
	let currentTime = $state(0);
	let duration = $state(0);
	let paused = $state(true);
	let profiles = $state<VideoTelemetryProfile[]>([]);
	let colorLevels = $state<ColorLevels[]>([]);
	let notes = $state<MediaNote[]>([]);
	let addingNote = $state(false);
	let drawing = $state(false);
	let pending = $state<
		| { kind: 'box'; box: [number, number, number, number]; t: number }
		| { kind: 'point'; point: [number, number]; t: number }
		| null
	>(null);
	let annotating = $state(false);
	// Detector categories plus anything already used in this clip.
	const SUGGESTED = [
		'fish',
		'turtle',
		'shark',
		'ray',
		'octopus',
		'jellyfish',
		'crustacean',
		'nudibranch',
		'hard coral',
		'soft coral',
		'branching coral',
		'massive coral',
		'sea fan',
		'anemone',
		'algae',
		'diver',
		'debris'
	];
	const categoryOptions = $derived([...new Set([...encounters.categories, ...SUGGESTED])]);
	let tab = $state<'encounter' | 'media'>('encounter');
	// Deep links like /media/<id>?t=512.3 (from passport, reef history) open at that time.
	let initialSeek = $state<number | null>(null);
	$effect(() => {
		const t = Number(page.url.searchParams.get('t'));
		initialSeek = Number.isFinite(t) && t > 0 ? t : null;
	});
	$effect(() => {
		if (initialSeek != null && player && duration > 0) {
			player.seek(initialSeek);
			initialSeek = null;
		}
	});

	onMount(() => {
		encounters.start();
		return () => encounters.stop();
	});

	async function loadProfiles(mediaId: string) {
		try {
			profiles = await mediaTelemetry(mediaId, 1);
		} catch {
			profiles = [];
		}
	}

	async function changeOffset(streamId: string, offsetS: number) {
		try {
			await setTelemetryAlignment(id, streamId, offsetS);
			await loadProfiles(id);
		} catch (e) {
			ui.error(e, 'Could not change alignment');
		}
	}

	$effect(() => {
		const current = id;
		loadError = null;
		profiles = [];
		colorLevels = [];
		notes = [];
		pending = null;
		drawing = false;
		addingNote = false;
		void loadProfiles(current);
		listMediaNotes(current)
			.then((n) => (notes = n))
			.catch(() => (notes = []));
		void encounters.load(current);
		library
			.loadMedia(current)
			.then((m) => (m.dive_id ? library.loadDive(m.dive_id) : null))
			.catch((e) => (loadError = e instanceof Error ? e.message : String(e)));
	});

	$effect(() => {
		if (encounters.selectedId) tab = 'encounter';
	});

	const asset = $derived(library.media[id]);
	// Colour levels come from the filmstrip; reload once it exists.
	$effect(() => {
		const current = id;
		if (asset?.kind !== 'VIDEO' || !asset.filmstrip_path) return;
		mediaColorLevels(current)
			.then((l) => {
				if (current === id) colorLevels = l;
			})
			.catch(() => (colorLevels = []));
	});
	const dive = $derived(asset?.dive_id ? library.dive(asset.dive_id) : undefined);
	const source = $derived(asset ? playbackSource(asset) : { url: null, isProxy: false });
	const job = $derived(asset ? jobs.activeForSubject('MEDIA', asset.id) : undefined);
	const fps = $derived(asset?.fps_num && asset.fps_den ? asset.fps_num / asset.fps_den : 30);
	const depthProfile = $derived(profiles.find((p) => p.samples.some((x) => x.depth_m != null)));
	const tempProfile = $derived(profiles.find((p) => p.samples.some((x) => x.temp_c != null)));
	const live = $derived.by(() => {
		const d = depthProfile ? sampleAt(depthProfile.samples, currentTime)?.depth_m : undefined;
		const t = tempProfile ? sampleAt(tempProfile.samples, currentTime)?.temp_c : undefined;
		const parts = [
			d != null ? `${d.toFixed(1)} m` : null,
			t != null ? `${t.toFixed(1)} °C` : null
		].filter(Boolean);
		return parts.length ? parts.join(' · ') : null;
	});
	const status = $derived.by(() => {
		if (!asset) return null;
		if (asset.file_status === 'MISSING') return 'Original file is missing';
		if (
			asset.kind === 'VIDEO' &&
			asset.proxy_status !== 'READY' &&
			job &&
			job.kind === 'media_ingest'
		)
			return `${stageLabel(job)} ${Math.round(job.progress * 100)}% · playing original meanwhile`;
		if (!source.isProxy && asset.kind === 'VIDEO') return 'Playing original (proxy pending)';
		return live;
	});
	const siblings = $derived(asset?.dive_id ? library.mediaForDive(asset.dive_id) : []);
	const index = $derived(siblings.findIndex((m) => m.id === id));
	const markers = $derived(
		encounters.visible.map((e, i) => ({
			id: e.id,
			start_s: e.start_s,
			end_s: e.end_s,
			label: e.identification?.display_name ?? e.category,
			color: categoryColor(e.category),
			lane: i % 3,
			selected: e.id === encounters.selectedId,
			dimmed: !!encounters.selectedId && e.id !== encounters.selectedId && !encounters.showAll
		}))
	);

	function goSibling(delta: number) {
		const next = siblings[index + delta];
		if (next) void goto(`/media/${next.id}`);
	}

	function pick(point: [number, number]) {
		if (!asset) return;
		player?.pause();
		pending = { kind: 'point', point, t: currentTime };
	}

	function drawn(box: [number, number, number, number]) {
		player?.pause();
		pending = { kind: 'box', box, t: currentTime };
	}

	async function trackPending(category: string) {
		if (!asset || !pending) return;
		annotating = true;
		try {
			const p = pending;
			await trackObject({
				media_id: asset.id,
				t_s: p.t,
				...(p.kind === 'box' ? { bbox: p.box } : { point: p.point }),
				category
			});
			ui.toast(
				'info',
				`Tracking ${category}`,
				'Segmenting the object and following it through the clip.'
			);
			pending = null;
			drawing = false;
		} catch (e) {
			ui.error(e, 'Could not start tracking');
		} finally {
			annotating = false;
		}
	}

	async function markPending(category: string) {
		if (!asset || pending?.kind !== 'box') return;
		annotating = true;
		try {
			const enc = await markFrame({
				media_id: asset.id,
				t_s: pending.t,
				bbox: pending.box,
				category
			});
			encounters.upsert(enc);
			await encounters.load(asset.id);
			encounters.selectedId = enc.id;
			pending = null;
			drawing = false;
		} catch (e) {
			ui.error(e, 'Could not save the annotation');
		} finally {
			annotating = false;
		}
	}

	function onKey(e: KeyboardEvent) {
		const tag = (e.target as HTMLElement)?.tagName;
		if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
		if (e.metaKey || e.ctrlKey || e.altKey) return;
		if (asset?.kind === 'VIDEO' && e.key === 'b') {
			drawing = !drawing;
			if (!drawing) pending = null;
			return;
		}
		if (asset?.kind === 'VIDEO' && e.key === 't') {
			e.preventDefault();
			player?.pause();
			addingNote = true;
			return;
		}
		if (e.key === 'Escape' && (drawing || pending)) {
			drawing = false;
			pending = null;
			return;
		}
		if (e.key !== 'n' && e.key !== 'p') return;
		const list = encounters.visible;
		const i = list.findIndex((x) => x.id === encounters.selectedId);
		const next = list[e.key === 'n' ? i + 1 : i - 1];
		if (next) {
			encounters.selectedId = next.id;
			player?.seek(next.start_s);
		}
	}

	const crumbs = $derived([
		{ label: 'Dives', href: '/dives' },
		...(dive
			? [
					{
						label: `Dive #${dive.dive_number ?? '—'}${dive.site_name ? ` · ${dive.site_name}` : ''}`,
						href: `/dives/${dive.id}`
					}
				]
			: [{ label: 'All media', href: '/media' }]),
		{ label: asset?.file_name ?? 'Media' }
	]);
</script>

<svelte:window onkeydown={onKey} />

<TopBar {crumbs}>
	{#snippet actions()}
		{#if asset?.kind === 'VIDEO'}
			<button
				class="btn btn-sm"
				class:btn-primary={drawing}
				onclick={() => {
					drawing = !drawing;
					if (!drawing) pending = null;
				}}
				aria-pressed={drawing}
				title="Draw a box on the video and label it (b)"
			>
				<Icon name="box" size={14} />
				{drawing ? 'Drawing… (Esc)' : 'Draw box'}
			</button>
			<button
				class="btn btn-sm"
				onclick={() => {
					player?.pause();
					addingNote = true;
				}}
				title="Add a note at the current time (t)"
			>
				<Icon name="note" size={14} /> Note
			</button>
		{/if}
		{#if siblings.length > 1}
			<button
				class="btn btn-ghost btn-icon"
				onclick={() => goSibling(-1)}
				disabled={index <= 0}
				aria-label="Previous clip"><Icon name="chevron-left" /></button
			>
			<span class="muted small">{index + 1} / {siblings.length}</span>
			<button
				class="btn btn-ghost btn-icon"
				onclick={() => goSibling(1)}
				disabled={index >= siblings.length - 1}
				aria-label="Next clip"><Icon name="chevron-right" /></button
			>
		{/if}
	{/snippet}
</TopBar>

{#if loadError}
	<EmptyState icon="warning" title="Media not found" description={loadError}>
		<a class="btn" href="/media">All media</a>
	</EmptyState>
{:else if !asset}
	<div class="center"><span class="spinner"></span></div>
{:else}
	<div class="workstation">
		<section class="stage">
			{#if asset.kind === 'VIDEO'}
				<VideoPlayer
					bind:this={player}
					src={source.url}
					poster={fileUrl(asset.thumbnail_path)}
					{fps}
					bind:currentTime
					bind:duration
					bind:paused
					{status}
					{colorLevels}
				>
					{#snippet overlay(rect, time)}
						<OverlayLayer
							{rect}
							{time}
							onpick={pick}
							{drawing}
							ondrawn={drawn}
							pending={pending?.kind === 'box'
								? pending.box
								: pending?.kind === 'point'
									? pending.point
									: null}
						/>
					{/snippet}
				</VideoPlayer>
				{#if pending}
					<AnnotateDialog
						kind={pending.kind}
						time={pending.t}
						categories={categoryOptions}
						busy={annotating}
						ontrack={trackPending}
						onmark={pending.kind === 'box' ? markPending : undefined}
						oncancel={() => (pending = null)}
					/>
				{/if}
			{:else}
				<div class="image-stage">
					{#if source.url}
						<img src={source.url} alt={asset.file_name} />
					{:else}
						<EmptyState
							icon="image"
							title="Image unavailable"
							description="The original file is missing."
							compact
						/>
					{/if}
				</div>
			{/if}
		</section>

		<aside class="inspector panel">
			<div class="tabs" role="tablist">
				<button
					role="tab"
					class:on={tab === 'encounter'}
					aria-selected={tab === 'encounter'}
					onclick={() => (tab = 'encounter')}
				>
					{encounters.selected ? 'Encounter' : 'Analysis'}
				</button>
				<button
					role="tab"
					class:on={tab === 'media'}
					aria-selected={tab === 'media'}
					onclick={() => (tab = 'media')}>Clip</button
				>
			</div>
			<div class="panel-body scroll">
				{#if tab === 'media'}
					<MediaInspector
						{asset}
						onremoved={() => goto(dive ? `/dives/${dive.id}` : '/media')}
					/>
				{:else if encounters.selected}
					<EncounterInspector
						encounter={encounters.selected}
						onseek={(t) => player?.seek(t)}
					/>
				{:else if asset.kind === 'VIDEO'}
					<div class="stack">
						<div>
							<h3>Local AI analysis</h3>
							<p class="muted small">
								Detects marine life and reef structures, tracks them and proposes
								identifications. Everything runs on this computer.
							</p>
						</div>
						<AnalysisControls {asset} />
						<p class="faint tiny">
							Tip: draw a box (b) to label something yourself, or ⌥-click an animal to
							track it. Keys: n / p step through encounters, t adds a note, c toggles
							clear water.
						</p>
					</div>
				{:else}
					<MediaInspector
						{asset}
						onremoved={() => goto(dive ? `/dives/${dive.id}` : '/media')}
					/>
				{/if}
			</div>
		</aside>

		{#if asset.kind === 'VIDEO'}
			<section class="bottom panel">
				<div class="panel-body stack">
					<Timeline
						duration={duration || asset.duration_s || 0}
						{currentTime}
						filmstrip={fileUrl(asset.filmstrip_path)}
						{markers}
						onseek={(t) => player?.seek(t)}
						onselect={(eid) => (encounters.selectedId = eid)}
						pins={notes.map((n) => ({ id: n.id, t_s: n.t_s, label: n.text }))}
					/>
					<EncounterList {currentTime} onseek={(t) => player?.seek(t)} />
					<NotesPanel
						mediaId={asset.id}
						bind:notes
						bind:adding={addingNote}
						{currentTime}
						onseek={(t) => player?.seek(t)}
					/>
					{#if profiles.length > 0}
						<DepthProfile
							{profiles}
							duration={duration || asset.duration_s || 0}
							{currentTime}
							onseek={(t) => player?.seek(t)}
							onoffset={changeOffset}
							onsuggest={(s) => suggestTelemetryAlignment(id, s)}
						/>
					{/if}
				</div>
			</section>
		{/if}
	</div>
{/if}

<style>
	.workstation {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: 1fr var(--inspector-width);
		grid-template-rows: 1fr auto;
		gap: var(--space-3);
		padding: var(--space-3);
	}
	.stage {
		grid-column: 1;
		grid-row: 1;
		min-height: 0;
		position: relative;
	}
	.inspector {
		grid-column: 2;
		grid-row: 1 / 3;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}
	.inspector .panel-body {
		flex: 1;
	}
	.tabs {
		display: flex;
		border-bottom: 1px solid var(--border);
	}
	.tabs button {
		flex: 1;
		padding: 0.55rem;
		background: none;
		border: none;
		border-bottom: 2px solid transparent;
		font-weight: 600;
		font-size: var(--text-sm);
		color: var(--text-muted);
		cursor: pointer;
	}
	.tabs button.on {
		color: var(--accent);
		border-bottom-color: var(--accent);
	}
	.bottom {
		grid-column: 1;
		grid-row: 2;
		max-height: 45vh;
		overflow: auto;
	}
	.image-stage {
		height: 100%;
		display: grid;
		place-items: center;
		background: var(--video-bg);
		border-radius: var(--radius-lg);
		overflow: hidden;
	}
	.image-stage img {
		max-width: 100%;
		max-height: 100%;
		object-fit: contain;
	}
	.small {
		font-size: var(--text-xs);
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.center {
		flex: 1;
		display: grid;
		place-items: center;
	}
</style>
