<script lang="ts">
	import type { MatchProposal, Observation } from '@reefchronicle/shared-types';
	import {
		CONDITION_FIELDS,
		CONDITION_LABELS,
		VERIFICATION_LABELS
	} from '@reefchronicle/shared-types';
	import { fileUrl } from '$lib/api/library';
	import Icon from './Icon.svelte';

	let {
		observation,
		link,
		selectedLeft = false,
		selectedRight = false,
		onleft,
		onright,
		onedit
	}: {
		observation: Observation;
		link?: MatchProposal;
		selectedLeft?: boolean;
		selectedRight?: boolean;
		onleft?: () => void;
		onright?: () => void;
		onedit?: () => void;
	} = $props();

	const thumb = $derived(fileUrl(observation.thumbnail_path));
	const flags = $derived(CONDITION_FIELDS.filter((f) => observation.condition?.[f]?.flag));
</script>

<article class="obs" class:a={selectedLeft} class:b={selectedRight}>
	<div class="thumb" style:background-image={thumb ? `url("${thumb}")` : null}>
		{#if !thumb}<Icon name="image" size={20} />{/if}
		<span class="date"
			>{observation.observed_at
				? new Date(observation.observed_at).toLocaleDateString()
				: 'undated'}</span
		>
	</div>
	<div class="body">
		<div class="row tiny">
			<span
				class="badge {observation.match_status === 'NEW_ENTITY'
					? 'badge-accent'
					: 'badge-teal'}"
			>
				{observation.match_status === 'NEW_ENTITY'
					? 'reference'
					: link
						? `match ${link.overall_score}/100`
						: 'linked'}
			</span>
			<span class="faint">{VERIFICATION_LABELS[observation.verification_state]}</span>
		</div>
		{#if observation.depth_m != null}
			<div class="tiny muted">
				{observation.depth_m.toFixed(1)} m {observation.depth_source === 'TELEMETRY'
					? '(telemetry)'
					: '(manual)'}
			</div>
		{/if}
		{#if flags.length}
			<div class="flags">
				{#each flags as f (f)}<span
						class="badge badge-coral tiny"
						title={observation.condition[f]?.note ?? ''}>{CONDITION_LABELS[f]}</span
					>{/each}
			</div>
		{/if}
		{#if observation.coverage_note}<p class="tiny faint">
				Coverage: {observation.coverage_note}
			</p>{/if}
		<div class="row actions">
			<button class="btn btn-sm" class:btn-primary={selectedLeft} onclick={onleft}>A</button>
			<button class="btn btn-sm" class:btn-primary={selectedRight} onclick={onright}>B</button
			>
			<button class="btn btn-sm btn-ghost" onclick={onedit}>Notes</button>
			{#if observation.media_asset_id}
				<a
					class="btn btn-sm btn-ghost"
					href="/media/{observation.media_asset_id}?t={observation.time_s ?? 0}"
					title="Open the video at this observation"
				>
					<Icon name="play" size={10} />
				</a>
			{/if}
		</div>
	</div>
</article>

<style>
	.obs {
		flex: 0 0 12.5rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		overflow: hidden;
		background: var(--bg-panel);
	}
	.obs.a {
		box-shadow: 0 0 0 2px var(--accent);
	}
	.obs.b {
		box-shadow: 0 0 0 2px var(--coral);
	}
	.obs.a.b {
		box-shadow: 0 0 0 2px var(--teal);
	}
	.thumb {
		position: relative;
		aspect-ratio: 4 / 3;
		background: var(--video-bg) center / cover no-repeat;
		display: grid;
		place-items: center;
		color: var(--sand-400);
	}
	.date {
		position: absolute;
		left: 0.375rem;
		bottom: 0.375rem;
		font-size: var(--text-xs);
		font-weight: 600;
		background: rgba(6, 18, 31, 0.75);
		color: #fff;
		padding: 0.1rem 0.4rem;
		border-radius: var(--radius-sm);
	}
	.body {
		padding: var(--space-2);
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.flags {
		display: flex;
		flex-wrap: wrap;
		gap: 3px;
	}
	.actions {
		gap: 0.25rem;
		flex-wrap: wrap;
	}
</style>
