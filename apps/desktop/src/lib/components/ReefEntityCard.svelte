<script lang="ts">
	import type { ReefEntity } from '@reefchronicle/shared-types';
	import { ENTITY_KIND_LABELS } from '@reefchronicle/shared-types';
	import { fileUrl } from '$lib/api/library';
	import { reef } from '$lib/state/reef.svelte';
	import Icon from './Icon.svelte';

	let { entity }: { entity: ReefEntity } = $props();
	const thumb = $derived(fileUrl(entity.thumbnail_path));
	const plot = $derived(reef.plot(entity.plot_id));
</script>

<a class="card ent" href="/reef/{entity.id}">
	<div class="thumb" style:background-image={thumb ? `url("${thumb}")` : null}>
		{#if !thumb}<Icon name="site" size={22} />{/if}
		<span class="code mono">{entity.code}</span>
	</div>
	<div class="body">
		<div class="title truncate">
			{entity.name ?? entity.taxon_name ?? ENTITY_KIND_LABELS[entity.kind]}
		</div>
		<div class="meta muted truncate">
			{ENTITY_KIND_LABELS[entity.kind]}{plot ? ` · ${plot.code}` : ''}
		</div>
		<div class="meta faint">
			{entity.observation_count} observation{entity.observation_count === 1 ? '' : 's'}
			{#if entity.last_observed_at}· last {new Date(
					entity.last_observed_at
				).toLocaleDateString()}{/if}
		</div>
	</div>
</a>

<style>
	.ent {
		display: flex;
		flex-direction: column;
		color: inherit;
		text-decoration: none;
	}
	.thumb {
		position: relative;
		aspect-ratio: 16 / 9;
		background: var(--video-bg) center / cover no-repeat;
		display: grid;
		place-items: center;
		color: var(--seafoam-300);
	}
	.code {
		position: absolute;
		top: var(--space-2);
		left: var(--space-2);
		font-size: var(--text-xs);
		font-weight: 700;
		background: rgba(6, 18, 31, 0.75);
		color: #fff;
		padding: 0.1rem 0.4rem;
		border-radius: var(--radius-sm);
	}
	.body {
		padding: var(--space-2) var(--space-3);
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.title {
		font-weight: 600;
		font-size: var(--text-sm);
	}
	.meta {
		font-size: var(--text-xs);
	}
</style>
