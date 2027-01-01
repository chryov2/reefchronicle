<script lang="ts">
	import { formatTimecode } from '@reefchronicle/shared-types';
	import type { Encounter } from '@reefchronicle/shared-types';
	import { fileUrl, type LookAlike } from '$lib/api/library';
	import Icon from './Icon.svelte';

	let {
		name,
		found,
		busy = false,
		showing = null,
		onapply,
		onskip,
		onshow
	}: {
		name: string;
		found: LookAlike[];
		busy?: boolean;
		/** The sighting now playing, when it is one of these. */
		showing?: string | null;
		onapply: (ids: string[]) => void;
		onskip: () => void;
		onshow: (e: Encounter) => void;
	} = $props();

	let skipped = $state<Record<string, boolean>>({});
	const ids = $derived(found.map((l) => l.encounter.id).filter((id) => !skipped[id]));
	let heading = $state<HTMLHeadingElement | null>(null);
	$effect(() => heading?.focus());
</script>

<div>
	<h2 bind:this={heading} tabindex="-1">
		{found.length} more {found.length === 1 ? 'looks' : 'look'} the same
	</h2>
	<p class="muted small">
		Saved as {name}. Untick any that are a different animal, then name the rest.
	</p>
</div>

<ul>
	{#each found as l (l.encounter.id)}
		{@const e = l.encounter}
		{@const thumb = fileUrl(e.thumbnail_path)}
		{@const said = e.identification?.display_name}
		<li class:showing={showing === e.id}>
			<label>
				<input
					type="checkbox"
					checked={!skipped[e.id]}
					disabled={busy}
					onchange={(ev) => (skipped[e.id] = !ev.currentTarget.checked)}
				/>
				<span class="thumb" style:background-image={thumb ? `url("${thumb}")` : null}
				></span>
				<span class="text">
					<span class="truncate"
						>{formatTimecode(e.start_s)} · {Math.round(l.similarity * 100)}% alike</span
					>
					<span class="muted tiny truncate" title={said}
						>{said ? `AI said ${said}` : 'AI gave no name'}</span
					>
				</span>
			</label>
			<button
				class="btn btn-sm btn-ghost btn-icon"
				onclick={() => onshow(e)}
				aria-label="Play the sighting at {formatTimecode(e.start_s)}"
				title="Play this sighting"><Icon name="play" size={12} /></button
			>
		</li>
	{/each}
</ul>

<div class="actions">
	<button class="btn btn-primary" onclick={() => onapply(ids)} disabled={busy || ids.length === 0}
		>Name {ids.length} {name}</button
	>
	<button class="btn" onclick={onskip} disabled={busy}>Not now</button>
</div>
<p class="muted small">
	Matched on looks only. Each name is saved as your own answer, and the AI’s suggestion is kept.
</p>

<style>
	h2:focus {
		outline: none;
		box-shadow: none;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-1) var(--space-2);
		border-radius: var(--radius-md);
	}
	li.showing {
		background: var(--bg-sunken);
	}
	label {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		cursor: pointer;
	}
	.thumb {
		flex: none;
		width: 4rem;
		aspect-ratio: 4 / 3;
		border-radius: var(--radius-sm);
		background: var(--video-bg) center / cover no-repeat;
	}
	.text {
		min-width: 0;
		display: flex;
		flex-direction: column;
		font-size: var(--text-sm);
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.small {
		font-size: var(--text-sm);
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
</style>
