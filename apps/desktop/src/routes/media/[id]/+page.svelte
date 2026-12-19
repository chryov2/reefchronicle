<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import TopBar from '$lib/components/TopBar.svelte';
	import VideoPlayer from '$lib/components/VideoPlayer.svelte';
	import Timeline from '$lib/components/Timeline.svelte';
	import MediaInspector from '$lib/components/MediaInspector.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { library } from '$lib/state/library.svelte';
	import { jobs, stageLabel } from '$lib/state/jobs.svelte';
	import { fileUrl, playbackSource } from '$lib/api/library';

	const id = $derived(page.params.id ?? '');
	let loadError = $state<string | null>(null);
	let player = $state<VideoPlayer | null>(null);
	let currentTime = $state(0);
	let duration = $state(0);
	let paused = $state(true);

	$effect(() => {
		const current = id;
		loadError = null;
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
	const status = $derived.by(() => {
		if (!asset) return null;
		if (asset.file_status === 'MISSING') return 'Original file is missing';
		if (asset.kind === 'VIDEO' && asset.proxy_status !== 'READY' && job)
			return `${stageLabel(job)} ${Math.round(job.progress * 100)}% · playing original meanwhile`;
		if (!source.isProxy && asset.kind === 'VIDEO') return 'Playing original (proxy pending)';
		return null;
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
					<div class="encounters-placeholder muted small">
						<Icon name="info" size={12} />
						Encounter markers appear here after AI analysis (Phase 4–5). Use ←/→ for frame
						stepping, space to play.
					</div>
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
