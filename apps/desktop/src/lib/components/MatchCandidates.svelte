<script lang="ts">
	import type { MatchComponents, MatchProposal } from '@reefchronicle/shared-types';
	import { fileUrl } from '$lib/api/library';
	import Icon from './Icon.svelte';

	let {
		proposals,
		busy = false,
		onconfirm,
		onreject
	}: {
		proposals: MatchProposal[];
		busy?: boolean;
		onconfirm?: (id: string) => void;
		onreject?: (id: string) => void;
	} = $props();

	const COMPONENTS: { key: keyof MatchComponents; label: string }[] = [
		{ key: 'visual', label: 'Visual' },
		{ key: 'shape', label: 'Shape' },
		{ key: 'taxonomy', label: 'Taxonomy' },
		{ key: 'plot', label: 'Plot' },
		{ key: 'depth', label: 'Depth' },
		{ key: 'landmark', label: 'Landmarks' }
	];

	const current = $derived(proposals.filter((p) => p.status !== 'SUPERSEDED'));
	const superseded = $derived(proposals.filter((p) => p.status === 'SUPERSEDED'));
	let showOld = $state(false);

	const badge = (s: string) =>
		s === 'CONFIRMED'
			? 'badge-teal'
			: s === 'REJECTED'
				? 'badge-coral'
				: s === 'SUPERSEDED'
					? ''
					: 'badge-warning';
</script>

{#snippet card(p: MatchProposal)}
	<li
		class="cand"
		class:confirmed={p.status === 'CONFIRMED'}
		class:rejected={p.status === 'REJECTED'}
	>
		<div class="row">
			<span class="rank mono">#{p.rank}</span>
			{#if p.candidate_thumbnail_path}
				<img src={fileUrl(p.candidate_thumbnail_path)} alt="" />
			{/if}
			<a class="code grow" href="/reef/{p.candidate_entity_id}"
				>{p.candidate_code ?? p.candidate_entity_id.slice(0, 8)}</a
			>
			<span
				class="score mono"
				title="Weighted mean of available components, 0–100. Not a probability."
				>{p.overall_score}<span class="faint">/100</span></span
			>
			<span class="badge {badge(p.status)}">{p.status.toLowerCase()}</span>
		</div>
		<dl class="comps">
			{#each COMPONENTS as c (c.key)}
				{@const v = p.components?.[c.key]}
				<dt>{c.label}</dt>
				<dd>
					{#if v == null}
						<span class="faint">n/a</span>
					{:else}
						<span class="bar"><span style:width="{Math.round(v * 100)}%"></span></span>
						<span class="mono">{Math.round(v * 100)}%</span>
					{/if}
				</dd>
			{/each}
		</dl>
		{#if p.mock}<p class="faint tiny">Scored with mock adapters (demonstration data).</p>{/if}
		{#if p.status === 'UNVERIFIED'}
			<div class="row">
				<button
					class="btn btn-sm btn-primary"
					onclick={() => onconfirm?.(p.id)}
					disabled={busy}><Icon name="check" size={12} /> Confirm</button
				>
				<button
					class="btn btn-sm btn-danger"
					onclick={() => onreject?.(p.id)}
					disabled={busy}><Icon name="x" size={12} /> Reject</button
				>
			</div>
		{:else if p.decision_note}
			<p class="faint tiny">“{p.decision_note}”</p>
		{/if}
	</li>
{/snippet}

{#if current.length === 0}
	<p class="muted small">
		No candidate matches yet. Use “Find matches”, or create a new reef entity if this colony has
		not been recorded before.
	</p>
{:else}
	<ul class="cands">
		{#each current as p (p.id)}{@render card(p)}{/each}
	</ul>
{/if}
{#if superseded.length > 0}
	<button class="btn btn-ghost btn-sm" onclick={() => (showOld = !showOld)}>
		<Icon name={showOld ? 'chevron-down' : 'chevron-right'} size={12} /> Earlier runs ({superseded.length})
	</button>
	{#if showOld}
		<ul class="cands old">
			{#each superseded as p (p.id)}{@render card(p)}{/each}
		</ul>
	{/if}
{/if}

<style>
	.cands {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.old {
		opacity: 0.6;
	}
	.cand {
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		padding: var(--space-2) var(--space-3);
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.cand.confirmed {
		border-color: var(--teal);
	}
	.cand.rejected {
		opacity: 0.55;
	}
	.rank {
		font-size: var(--text-xs);
		color: var(--text-faint);
	}
	img {
		width: 2.75rem;
		height: 1.875rem;
		object-fit: cover;
		border-radius: 0.25rem;
	}
	.code {
		font-weight: 700;
	}
	.score {
		font-weight: 700;
		font-size: var(--text-lg);
	}
	.comps {
		display: grid;
		grid-template-columns: 5.5rem 1fr;
		gap: 2px var(--space-2);
		margin: 0;
		font-size: var(--text-xs);
	}
	.comps dt {
		color: var(--text-muted);
	}
	.comps dd {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 0.375rem;
	}
	.bar {
		flex: 1;
		height: 0.3125rem;
		background: var(--bg-sunken);
		border-radius: 3px;
		overflow: hidden;
	}
	.bar > span {
		display: block;
		height: 100%;
		background: var(--accent);
	}
	.small {
		font-size: var(--text-sm);
	}
	.tiny {
		font-size: var(--text-xs);
	}
</style>
