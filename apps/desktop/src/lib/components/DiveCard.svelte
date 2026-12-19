<script lang="ts">
	import type { Dive } from '@reefchronicle/shared-types';
	import { formatTimecode } from '@reefchronicle/shared-types';
	import Icon from './Icon.svelte';

	let { dive, thumbnail = null }: { dive: Dive; thumbnail?: string | null } = $props();

	const date = $derived(
		dive.started_at
			? new Date(dive.started_at).toLocaleDateString(undefined, {
					year: 'numeric',
					month: 'short',
					day: 'numeric'
				})
			: 'Date not set'
	);
</script>

<a href="/dives/{dive.id}" class="card dive-card">
	<div class="thumb" style:background-image={thumbnail ? `url(${thumbnail})` : null}>
		{#if !thumbnail}
			<Icon name="dive" size={28} />
		{/if}
		<span class="number">#{dive.dive_number ?? '—'}</span>
	</div>
	<div class="body">
		<div class="title truncate">{dive.site_name ?? 'Unnamed site'}</div>
		<div class="meta muted">{date}</div>
		<div class="stats">
			{#if dive.max_depth_m != null}
				<span title="Maximum depth"
					><Icon name="depth" size={12} /> {dive.max_depth_m.toFixed(1)} m</span
				>
			{/if}
			{#if dive.duration_s != null}
				<span title="Duration"
					><Icon name="clock" size={12} /> {formatTimecode(dive.duration_s)}</span
				>
			{/if}
			{#if dive.water_temp_c != null}
				<span title="Water temperature"
					><Icon name="temp" size={12} /> {dive.water_temp_c.toFixed(0)}°C</span
				>
			{/if}
			<span title="Media files"><Icon name="film" size={12} /> {dive.media_count}</span>
		</div>
	</div>
</a>

<style>
	.dive-card {
		display: flex;
		flex-direction: column;
		color: inherit;
		text-decoration: none;
	}
	.dive-card:hover {
		text-decoration: none;
	}
	.thumb {
		aspect-ratio: 16 / 9;
		background: linear-gradient(160deg, var(--navy-700), var(--navy-950));
		background-size: cover;
		background-position: center;
		display: grid;
		place-items: center;
		color: var(--seafoam-300);
		position: relative;
	}
	.number {
		position: absolute;
		top: var(--space-2);
		left: var(--space-2);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		background: rgba(6, 18, 31, 0.65);
		color: #fff;
		padding: 0.1rem 0.4rem;
		border-radius: var(--radius-sm);
	}
	.body {
		padding: var(--space-3);
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
	}
	.title {
		font-weight: 600;
	}
	.meta {
		font-size: var(--text-xs);
	}
	.stats {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-3);
		margin-top: var(--space-2);
		font-size: var(--text-xs);
		color: var(--text-muted);
	}
	.stats span {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
	}
</style>
