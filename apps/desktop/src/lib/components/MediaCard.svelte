<script lang="ts">
	import type { MediaAsset } from '@reefchronicle/shared-types';
	import { formatBytes, formatTimecode } from '@reefchronicle/shared-types';
	import { fileUrl } from '$lib/api/library';
	import { jobs, stageLabel } from '$lib/state/jobs.svelte';
	import Icon from './Icon.svelte';

	let { asset, href }: { asset: MediaAsset; href?: string } = $props();

	const thumb = $derived(fileUrl(asset.thumbnail_path));
	const job = $derived(jobs.activeForSubject('MEDIA', asset.id));
	const status = $derived.by(() => {
		if (asset.file_status === 'MISSING') return { label: 'Missing file', cls: 'badge-coral' };
		if (asset.import_status === 'DUPLICATE')
			return { label: 'Duplicate', cls: 'badge-warning' };
		if (job) return { label: stageLabel(job), cls: 'badge-accent' };
		if (asset.import_status === 'FAILED' || asset.proxy_status === 'FAILED')
			return { label: 'Processing failed', cls: 'badge-coral' };
		if (asset.kind === 'VIDEO' && asset.proxy_status === 'PENDING')
			return { label: 'Queued', cls: '' };
		return null;
	});
	const link = $derived(href ?? `/media/${asset.id}`);
</script>

<a href={link} class="card media-card">
	<div class="thumb" style:background-image={thumb ? `url("${thumb}")` : null}>
		{#if !thumb}
			<Icon name={asset.kind === 'VIDEO' ? 'film' : 'image'} size={26} />
		{/if}
		{#if asset.duration_s != null}
			<span class="duration mono">{formatTimecode(asset.duration_s)}</span>
		{/if}
		{#if job}
			<span class="progress job"
				><span style:width="{Math.round(job.progress * 100)}%"></span></span
			>
		{/if}
	</div>
	<div class="body">
		<div class="row">
			<span class="title truncate grow" title={asset.file_name}>{asset.file_name}</span>
			{#if status}<span class="badge {status.cls}">{status.label}</span>{/if}
		</div>
		<div class="meta muted truncate">
			{#if asset.width && asset.height}{asset.width}×{asset.height} ·
			{/if}
			{formatBytes(asset.file_size_bytes)}
			{#if asset.camera_make}
				· {asset.camera_make}{/if}
			{#if asset.has_gpmf}
				· GPS telemetry{/if}
		</div>
	</div>
</a>

<style>
	.media-card {
		display: flex;
		flex-direction: column;
		color: inherit;
		text-decoration: none;
	}
	.media-card:hover {
		text-decoration: none;
	}
	.thumb {
		aspect-ratio: 16 / 9;
		background-color: var(--video-bg);
		background-size: cover;
		background-position: center;
		display: grid;
		place-items: center;
		color: var(--sand-400);
		position: relative;
	}
	.duration {
		position: absolute;
		right: var(--space-2);
		bottom: var(--space-2);
		font-size: var(--text-xs);
		background: rgba(6, 18, 31, 0.7);
		color: #fff;
		padding: 0.1rem 0.4rem;
		border-radius: var(--radius-sm);
	}
	.job {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		border-radius: 0;
		height: 0.25rem;
	}
	.body {
		padding: var(--space-2) var(--space-3);
		display: flex;
		flex-direction: column;
		gap: 0.15rem;
	}
	.title {
		font-weight: 600;
		font-size: var(--text-sm);
	}
	.meta {
		font-size: var(--text-xs);
	}
</style>
