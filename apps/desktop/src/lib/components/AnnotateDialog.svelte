<script lang="ts">
	import { formatTimecode } from '@reefchronicle/shared-types';

	/**
	 * Asks what was drawn (or clicked) on the video. A drawn box can be saved for this frame
	 * only (the user's own annotation, no AI) or tracked through the clip by the AI tracker;
	 * a clicked point can only be tracked.
	 */
	let {
		kind,
		time,
		categories,
		busy = false,
		ontrack,
		onmark,
		oncancel
	}: {
		kind: 'box' | 'point';
		time: number;
		categories: string[];
		busy?: boolean;
		ontrack: (category: string) => void;
		onmark?: (category: string) => void;
		oncancel: () => void;
	} = $props();

	const LAST = 'reefchronicle.lastAnnotationCategory';
	function lastCategory(): string {
		try {
			return localStorage.getItem(LAST) ?? '';
		} catch {
			return '';
		}
	}
	let category = $state(lastCategory());
	const clean = $derived(category.trim().toLowerCase());
	let input = $state<HTMLInputElement | null>(null);
	$effect(() => input?.focus());

	function remember() {
		try {
			localStorage.setItem(LAST, clean);
		} catch {
			/* storage unavailable */
		}
	}
	function submit(action: 'track' | 'mark') {
		if (!clean || busy) return;
		remember();
		if (action === 'mark') onmark?.(clean);
		else ontrack(clean);
	}
	function onkeydown(e: KeyboardEvent) {
		e.stopPropagation();
		if (e.key === 'Escape') oncancel();
		if (e.key === 'Enter') submit(kind === 'box' ? 'mark' : 'track');
	}
</script>

<div class="annotate panel" role="dialog" aria-label="Annotate" tabindex="-1" {onkeydown}>
	<div class="head">
		<strong>{kind === 'box' ? 'Label this box' : 'Track this object'}</strong>
		<span class="muted mono small">{formatTimecode(time, true)}</span>
	</div>
	<label class="field">
		<span class="muted small">What is it?</span>
		<input
			bind:this={input}
			class="input"
			list="annotate-categories"
			placeholder="e.g. turtle, hard coral, debris"
			bind:value={category}
			maxlength="60"
		/>
		<datalist id="annotate-categories">
			{#each categories as c (c)}<option value={c}></option>{/each}
		</datalist>
	</label>
	<div class="row actions">
		{#if kind === 'box' && onmark}
			<button
				class="btn btn-sm btn-primary"
				onclick={() => submit('mark')}
				disabled={!clean || busy}
				title="Save this box on this frame (Enter)">This frame</button
			>
		{/if}
		<button
			class="btn btn-sm"
			class:btn-primary={kind === 'point'}
			onclick={() => submit('track')}
			disabled={!clean || busy}
			title="Follow it through the clip with the AI tracker">Track it</button
		>
		<button class="btn btn-sm btn-ghost" onclick={oncancel}>Cancel</button>
	</div>
	<p class="faint small">
		{kind === 'box'
			? 'This frame saves your own annotation. Track it runs the tracker; its outline is AI output to review.'
			: 'The tracker follows the clicked object; its outline is AI output to review.'}
	</p>
</div>

<style>
	.annotate {
		position: absolute;
		top: var(--space-3);
		right: var(--space-3);
		z-index: 5;
		width: min(18.75rem, calc(100% - 2 * var(--space-3)));
		padding: var(--space-3);
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		box-shadow: var(--shadow-lg, 0 8px 24px rgba(0, 0, 0, 0.35));
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}
	.actions {
		gap: var(--space-2);
		flex-wrap: wrap;
	}
	.small {
		font-size: var(--text-xs);
		margin: 0;
	}
</style>
