<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import TopBar from '$lib/components/TopBar.svelte';
	import VideoPlayer from '$lib/components/VideoPlayer.svelte';
	import Timeline from '$lib/components/Timeline.svelte';
	import MediaInspector from '$lib/components/MediaInspector.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import DepthProfile from '$lib/components/DepthProfile.svelte';
	import type { VideoTelemetryProfile } from '@reefchronicle/shared-types';
	import { sampleAt } from '@reefchronicle/shared-types';
	import { ui } from '$lib/state/ui.svelte';
	import { library } from '$lib/state/library.svelte';
	import { jobs, stageLabel } from '$lib/state/jobs.svelte';
	import {
		fileUrl,
		playbackSource,
		mediaTelemetry,
		setTelemetryAlignment,
		suggestTelemetryAlignment
	} from '$lib/api/library';

	const id = $derived(page.params.id ?? '');
	let loadError = $state<string | null>(null);
	let player = $state<VideoPlayer | null>(null);
	let currentTime = $state(0);
	let duration = $state(0);
	let paused = $state(true);
	let profiles = $state<VideoTelemetryProfile[]>([]);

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
		void loadProfiles(current);
		library
			.loadMedia(current)
			.then((m) => (m.dive_id ? library.loadDive(m.dive_id) : null))
			.catch((e) => (loadError = e instanceof Error ? e.message : String(e)));
	});

	const asset = $derived(library.media[id]);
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
		if (asset.kind === 'VIDEO' && asset.proxy_status !== 'READY' && job)
			return `${stageLabel(job)} ${Math.round(job.progress * 100)}% · playing original meanwhile`;
		if (!source.isProxy && asset.kind === 'VIDEO') return 'Playing original (proxy pending)';
		return live;
	});
	const siblings = $derived(asset?.dive_id ? library.mediaForDive(asset.dive_id) : []);
	const index = $derived(siblings.findIndex((m) => m.id === id));

	function goSibling(delta: number) {
		const next = siblings[index + delta];
		if (next) void goto(`/media/${next.id}`);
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

<TopBar {crumbs}>
	{#snippet actions()}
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
				/>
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

		<aside class="inspector panel scroll">
			<div class="panel-header">
				<h3 class="truncate" title={asset.file_name}>{asset.file_name}</h3>
				<span class="badge {asset.kind === 'VIDEO' ? 'badge-accent' : 'badge-teal'}"
					>{asset.kind.toLowerCase()}</span
				>
			</div>
			<div class="panel-body">
				<MediaInspector
					{asset}
					onremoved={() => goto(dive ? `/dives/${dive.id}` : '/media')}
				/>
			</div>
		</aside>

		{#if asset.kind === 'VIDEO'}
			<section class="bottom panel">
				<div class="panel-body">
					<Timeline
						duration={duration || asset.duration_s || 0}
						{currentTime}
						filmstrip={fileUrl(asset.filmstrip_path)}
						onseek={(t) => player?.seek(t)}
					/>
					{#if profiles.length > 0}
						<div class="profile-wrap">
							<DepthProfile
								{profiles}
								duration={duration || asset.duration_s || 0}
								{currentTime}
								onseek={(t) => player?.seek(t)}
								onoffset={changeOffset}
								onsuggest={(s) => suggestTelemetryAlignment(id, s)}
							/>
						</div>
					{:else}
						<div class="encounters-placeholder muted small">
							<Icon name="info" size={12} />
							No telemetry aligned to this clip yet. Import a dive-computer file on the
							dive page to see depth and temperature here.
						</div>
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
	}
	.inspector {
		grid-column: 2;
		grid-row: 1 / 3;
		min-height: 0;
	}
	.bottom {
		grid-column: 1;
		grid-row: 2;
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
	.profile-wrap {
		margin-top: var(--space-3);
	}
	.encounters-placeholder {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin-top: var(--space-3);
	}
	.small {
		font-size: var(--text-xs);
	}
	.center {
		flex: 1;
		display: grid;
		place-items: center;
	}
</style>
