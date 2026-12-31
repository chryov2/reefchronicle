<script lang="ts">
	import type { Observation } from '@reefchronicle/shared-types';
	import { CONDITION_FIELDS, CONDITION_LABELS } from '@reefchronicle/shared-types';
	import { fileUrl } from '$lib/api/library';
	import Icon from './Icon.svelte';

	let { left, right }: { left: Observation | null; right: Observation | null } = $props();

	const days = $derived.by(() => {
		if (!left?.observed_at || !right?.observed_at) return null;
		return Math.round(
			(new Date(right.observed_at).getTime() - new Date(left.observed_at).getTime()) /
				86_400_000
		);
	});
</script>

{#snippet side(o: Observation | null, label: string)}
	<figure class="side">
		<figcaption class="row">
			<span class="badge badge-accent">{label}</span>
			<span>{o?.observed_at ? new Date(o.observed_at).toLocaleString() : 'undated'}</span>
			{#if o?.media_asset_id}
				<a class="small" href="/media/{o.media_asset_id}?t={o.time_s ?? 0}"
					><Icon name="play" size={10} /> video</a
				>
			{/if}
		</figcaption>
		{#if o?.thumbnail_path}
			<img src={fileUrl(o.thumbnail_path)} alt="Observation {label}" />
		{:else}
			<div class="noimg"><Icon name="image" size={24} /><span>No image</span></div>
		{/if}
		{#if o}
			<ul class="small">
				{#each CONDITION_FIELDS.filter((f) => o.condition?.[f]?.flag) as f (f)}
					<li>
						{CONDITION_LABELS[f]}{o.condition[f]?.note
							? `: ${o.condition[f]?.note}`
							: ''}
					</li>
				{:else}
					<li class="faint">No condition flags recorded</li>
				{/each}
			</ul>
			{#if o.coverage_note}<p class="faint small">Coverage: {o.coverage_note}</p>{/if}
		{/if}
	</figure>
{/snippet}

{#if !left || !right}
	<p class="muted">Select two observations (A and B) on the timeline.</p>
{:else}
	<div class="cmp">
		{@render side(left, 'A')}
		{@render side(right, 'B')}
	</div>
	<p class="faint small">
		{#if days != null}{Math.abs(days)} days apart.
		{/if}
		Images are uncalibrated (different distance, angle and lighting), so differences are qualitative
		only.
	</p>
{/if}

<style>
	.cmp {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--space-4);
	}
	.side {
		margin: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.side img {
		width: 100%;
		aspect-ratio: 4 / 3;
		object-fit: contain;
		background: var(--video-bg);
		border-radius: var(--radius-md);
	}
	.noimg {
		aspect-ratio: 4 / 3;
		display: grid;
		place-items: center;
		align-content: center;
		gap: 0.25rem;
		background: var(--bg-sunken);
		border-radius: var(--radius-md);
		color: var(--text-faint);
	}
	ul {
		margin: 0;
		padding-left: 1rem;
	}
	.small {
		font-size: var(--text-sm);
	}
</style>
