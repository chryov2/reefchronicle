<script lang="ts">
	import { VERIFICATION_LABELS, formatTimecode } from '@reefchronicle/shared-types';
	import type { Encounter } from '@reefchronicle/shared-types';
	import { fileUrl } from '$lib/api/library';
	import { library } from '$lib/state/library.svelte';
	import Icon from './Icon.svelte';

	let { items, oncheck }: { items: Encounter[]; oncheck: (e: Encounter) => void } = $props();

	type Filter = 'all' | 'check' | 'confirmed' | 'removed';
	let filter = $state<Filter>('all');

	const kindOf = (e: Encounter): Filter =>
		e.verification_state === 'AI_UNVERIFIED'
			? 'check'
			: e.verification_state === 'REJECTED'
				? 'removed'
				: 'confirmed';
	// "Nothing there" was the answer for removed ones, so "All" leaves them out.
	const matches = (e: Encounter, f: Filter) =>
		f === 'all' ? kindOf(e) !== 'removed' : kindOf(e) === f;
	const filters = $derived(
		(
			[
				['all', 'All'],
				['check', 'To check'],
				['confirmed', 'Confirmed'],
				['removed', 'Removed']
			] as [Filter, string][]
		).map(([id, label]) => ({ id, label, count: items.filter((e) => matches(e, id)).length }))
	);
	const shown = $derived(items.filter((e) => matches(e, filter)));

	const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
	function nameOf(e: Encounter): string {
		const i = e.identification;
		return capital(i?.common_name ?? i?.display_name ?? `Unnamed ${e.category}`);
	}
	function placeOf(e: Encounter): string {
		const asset = library.media[e.media_asset_id];
		const dive = asset?.dive_id ? library.dive(asset.dive_id) : undefined;
		const time = formatTimecode(e.start_s);
		return dive ? `Dive #${dive.dive_number ?? '—'} · ${time}` : time;
	}

	$effect(() => {
		for (const id of new Set(items.map((e) => e.media_asset_id)))
			if (!library.media[id]) void library.loadMedia(id).catch(() => {});
	});
</script>

<div class="filters" role="group" aria-label="Show">
	{#each filters as f (f.id)}
		<button
			class="chip"
			class:on={filter === f.id}
			aria-pressed={filter === f.id}
			onclick={() => (filter = f.id)}>{f.label} {f.count}</button
		>
	{/each}
</div>

{#if shown.length === 0}
	<p class="muted">No sightings here.</p>
{:else}
	<ul class="grid">
		{#each shown as e (e.id)}
			{@const thumb = fileUrl(e.thumbnail_path)}
			{@const name = nameOf(e)}
			{@const kind = kindOf(e)}
			<li class="card">
				<a
					class="open"
					href="/media/{e.media_asset_id}?t={e.start_s}"
					title="Open in the clip"
				>
					<span class="thumb" style:background-image={thumb ? `url("${thumb}")` : null}>
						{#if !thumb}<Icon name="image" size={24} />{/if}
					</span>
					<span class="text">
						<span class="name truncate" title={name}>{name}</span>
						<span class="muted tiny truncate" title={e.identification?.display_name}
							>{e.identification?.common_name
								? e.identification.display_name
								: capital(e.category)}</span
						>
						<span class="muted tiny truncate">{placeOf(e)}</span>
					</span>
				</a>
				<div class="foot">
					<span
						class="badge truncate {kind === 'check'
							? 'badge-warning'
							: kind === 'removed'
								? 'badge-coral'
								: 'badge-success'}"
						>{VERIFICATION_LABELS[e.verification_state]}</span
					>
					{#if e.mock}<span class="badge badge-warning">demo</span>{/if}
					{#if kind === 'check'}
						<button
							class="btn btn-sm"
							onclick={() => oncheck(e)}
							aria-label="Check {name} at {formatTimecode(e.start_s)}">Check</button
						>
					{/if}
				</div>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.chip {
		border: 1px solid var(--border);
		background: var(--bg-panel);
		color: inherit;
		border-radius: var(--radius-pill);
		padding: 0.35rem 0.8rem;
		font-size: var(--text-sm);
		cursor: pointer;
	}
	.chip.on {
		border-color: var(--accent);
		color: var(--accent);
		font-weight: 600;
	}
	.grid {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr));
		gap: var(--space-4);
	}
	li {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow: hidden;
	}
	.open {
		display: block;
		color: inherit;
		text-decoration: none;
	}
	.open:hover .name {
		text-decoration: underline;
	}
	.thumb {
		display: grid;
		place-items: center;
		aspect-ratio: 4 / 3;
		background: var(--video-bg) center / contain no-repeat;
		color: var(--sand-400);
	}
	.text {
		display: flex;
		flex-direction: column;
		gap: 0.15rem;
		padding: var(--space-3) var(--space-3) 0;
	}
	.name {
		font-weight: 600;
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.foot {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-height: 2.75rem;
		padding: var(--space-2) var(--space-3);
	}
	.foot .btn {
		margin-left: auto;
	}
</style>
