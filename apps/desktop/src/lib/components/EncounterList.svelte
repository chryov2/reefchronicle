<script lang="ts">
	import { VERIFICATION_LABELS, formatTimecode } from '@reefchronicle/shared-types';
	import { fileUrl } from '$lib/api/library';
	import { encounters, categoryColor, OVERLAY_MODES } from '$lib/state/encounters.svelte';
	import Icon from './Icon.svelte';

	let { currentTime, onseek }: { currentTime: number; onseek?: (t: number) => void } = $props();

	const stateBadge = (s: string) =>
		s === 'REJECTED'
			? 'badge-coral'
			: s === 'AI_UNVERIFIED'
				? 'badge-warning'
				: s === 'EXPERT_VERIFIED'
					? 'badge-teal'
					: 'badge-success';

	function pick(id: string, start: number) {
		encounters.selectedId = id;
		onseek?.(start);
	}
</script>

<div class="encounter-list">
	<div class="toolbar">
		<span class="count">
			{encounters.visible.length} encounter{encounters.visible.length === 1 ? '' : 's'}
			{#if encounters.encounters.some((e) => e.mock)}
				<span class="badge badge-warning" title="Produced by mock adapters"
					>demonstration data</span
				>
			{/if}
		</span>
		<div class="filters">
			{#each encounters.categories as c (c)}
				<button
					class="chip"
					class:off={encounters.hiddenCategories.has(c)}
					style:--chip={categoryColor(c)}
					onclick={() => encounters.toggleCategory(c)}
					title="Toggle {c}"
				>
					<span class="dot"></span>{c}
				</button>
			{/each}
		</div>
		<label class="row small">
			<span class="muted">Overlay</span>
			<select class="select" bind:value={encounters.overlayMode}>
				{#each OVERLAY_MODES as m (m.value)}<option value={m.value}>{m.label}</option
					>{/each}
			</select>
		</label>
		<label class="row small" title="Name chips on the video">
			<span class="muted">Labels</span>
			<select class="select" bind:value={encounters.labels}>
				<option value="all">All</option>
				<option value="selected">Selected / hover</option>
			</select>
		</label>
		<label class="row small" title="Show every encounter or only the selected one">
			<input type="checkbox" bind:checked={encounters.showAll} /> All
		</label>
	</div>

	{#if encounters.visible.length === 0}
		<p class="muted small empty">
			{encounters.loading
				? 'Loading encounters…'
				: 'No encounters yet. Run the AI analysis, draw a box (b), or ⌥-click an object in the video to track it.'}
		</p>
	{:else}
		<ul class="cards">
			{#each encounters.visible as e (e.id)}
				{@const thumb = fileUrl(e.thumbnail_path)}
				{@const active = currentTime >= e.start_s && currentTime <= e.end_s}
				<li>
					<button
						class="card enc"
						class:selected={e.id === encounters.selectedId}
						class:active
						onclick={() => pick(e.id, e.start_s)}
						style:--c={categoryColor(e.category)}
					>
						<div
							class="thumb"
							style:background-image={thumb ? `url("${thumb}")` : null}
						>
							{#if !thumb}<Icon name="film" size={16} />{/if}
							<span class="tc mono">{formatTimecode(e.start_s)}</span>
						</div>
						<div class="body">
							<div class="name truncate">
								{e.identification?.display_name ?? e.category}
							</div>
							<div class="meta truncate">
								<span class="cat">{e.category}</span>
								· {formatTimecode(e.end_s - e.start_s)}
							</div>
							<span class="badge {stateBadge(e.verification_state)} tiny"
								>{VERIFICATION_LABELS[e.verification_state]}</span
							>
						</div>
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.encounter-list {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.toolbar {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		flex-wrap: wrap;
	}
	.count {
		font-size: var(--text-sm);
		font-weight: 600;
		display: inline-flex;
		gap: var(--space-2);
		align-items: center;
	}
	.filters {
		display: flex;
		gap: 0.25rem;
		flex-wrap: wrap;
		flex: 1;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
		border: 1px solid var(--border);
		background: var(--bg-panel);
		border-radius: var(--radius-pill);
		padding: 0.1rem 0.5rem;
		font-size: var(--text-xs);
		cursor: pointer;
	}
	.chip.off {
		opacity: 0.45;
		text-decoration: line-through;
	}
	.dot {
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: var(--chip);
	}
	.small {
		font-size: var(--text-xs);
	}
	.small .select {
		width: auto;
		padding: 0.15rem 0.4rem;
		font-size: var(--text-xs);
	}
	.empty {
		padding: var(--space-2) 0;
	}
	.cards {
		list-style: none;
		margin: 0;
		padding: 2px;
		display: flex;
		gap: var(--space-2);
		overflow-x: auto;
	}
	.enc {
		display: flex;
		flex-direction: column;
		width: 9.375rem;
		padding: 0;
		text-align: left;
		border-top: 3px solid var(--c);
		color: inherit;
	}
	.enc.selected {
		box-shadow: 0 0 0 2px var(--c);
	}
	.enc.active .thumb::after {
		content: '';
		position: absolute;
		inset: 0;
		box-shadow: inset 0 0 0 2px var(--coral-400);
	}
	.thumb {
		position: relative;
		aspect-ratio: 16 / 9;
		background: var(--video-bg) center / cover no-repeat;
		color: var(--sand-400);
		display: grid;
		place-items: center;
	}
	.tc {
		position: absolute;
		left: 0.25rem;
		bottom: 0.25rem;
		font-size: var(--text-2xs);
		background: rgba(6, 18, 31, 0.7);
		color: #fff;
		padding: 0 0.25rem;
		border-radius: 3px;
	}
	.body {
		padding: 0.35rem 0.5rem 0.45rem;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.name {
		font-size: var(--text-sm);
		font-weight: 600;
	}
	.meta {
		font-size: var(--text-xs);
		color: var(--text-muted);
	}
	/* The category colour is a dot, so the text stays readable on white. */
	.cat::before {
		content: '';
		display: inline-block;
		width: 0.5rem;
		height: 0.5rem;
		margin-right: 0.25rem;
		border-radius: 50%;
		background: var(--c);
	}
	.cat {
		font-weight: 600;
	}
	.tiny {
		font-size: var(--text-2xs);
		padding: 0 0.4rem;
		align-self: flex-start;
	}
</style>
