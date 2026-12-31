<script lang="ts">
	import { formatTimecode } from '@reefchronicle/shared-types';
	import {
		addMediaNote,
		deleteMediaNote,
		updateMediaNote,
		type MediaNote
	} from '$lib/api/library';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';

	/** Timestamped notes on a video. Edits and deletions are kept in provenance. */
	let {
		mediaId,
		notes = $bindable([]),
		currentTime,
		onseek,
		adding = $bindable(false)
	}: {
		mediaId: string;
		notes: MediaNote[];
		currentTime: number;
		onseek?: (t: number) => void;
		adding?: boolean;
	} = $props();

	let draft = $state('');
	let draftTime = $state(0);
	let editingId = $state<string | null>(null);
	let editText = $state('');
	let busy = $state(false);
	let input = $state<HTMLTextAreaElement | null>(null);

	$effect(() => {
		if (adding) {
			draftTime = currentTime;
			queueMicrotask(() => input?.focus());
		}
	});

	const sorted = (list: MediaNote[]) =>
		[...list].sort((a, b) => a.t_s - b.t_s || a.created_at.localeCompare(b.created_at));

	async function save() {
		if (!draft.trim() || busy) return;
		busy = true;
		try {
			const note = await addMediaNote(mediaId, draftTime, draft);
			notes = sorted([...notes, note]);
			draft = '';
			adding = false;
		} catch (e) {
			ui.error(e, 'Could not save the note');
		} finally {
			busy = false;
		}
	}

	async function saveEdit(id: string) {
		if (!editText.trim() || busy) return;
		busy = true;
		try {
			const note = await updateMediaNote(id, editText);
			notes = notes.map((n) => (n.id === id ? note : n));
			editingId = null;
		} catch (e) {
			ui.error(e, 'Could not change the note');
		} finally {
			busy = false;
		}
	}

	async function remove(id: string) {
		busy = true;
		try {
			await deleteMediaNote(id);
			notes = notes.filter((n) => n.id !== id);
		} catch (e) {
			ui.error(e, 'Could not delete the note');
		} finally {
			busy = false;
		}
	}

	function keys(e: KeyboardEvent, submit: () => void, cancel: () => void) {
		e.stopPropagation();
		if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) submit();
		if (e.key === 'Escape') cancel();
	}
</script>

<div class="notes">
	<div class="toolbar">
		<span class="title">Notes <span class="muted">({notes.length})</span></span>
		{#if !adding}
			<button
				class="btn btn-sm btn-ghost"
				onclick={() => (adding = true)}
				title="Add note (t)"
			>
				<Icon name="note" size={14} /> Add note at {formatTimecode(currentTime)}
			</button>
		{/if}
	</div>
	{#if adding}
		<div class="compose">
			<span class="mono small">{formatTimecode(draftTime, true)}</span>
			<textarea
				bind:this={input}
				class="input"
				rows="2"
				maxlength="4000"
				placeholder="What happens here? (⌘↵ to save, Esc to cancel)"
				bind:value={draft}
				onkeydown={(e) =>
					keys(e, save, () => {
						adding = false;
						draft = '';
					})}></textarea>
			<div class="row">
				<button
					class="btn btn-sm btn-primary"
					onclick={save}
					disabled={!draft.trim() || busy}>Save</button
				>
				<button
					class="btn btn-sm btn-ghost"
					onclick={() => {
						adding = false;
						draft = '';
					}}>Cancel</button
				>
			</div>
		</div>
	{/if}
	{#if notes.length > 0}
		<ul>
			{#each notes as n (n.id)}
				<li class:near={Math.abs(currentTime - n.t_s) < 1}>
					<button class="link mono small" onclick={() => onseek?.(n.t_s)}
						>{formatTimecode(n.t_s)}</button
					>
					{#if editingId === n.id}
						<textarea
							class="input"
							rows="2"
							maxlength="4000"
							bind:value={editText}
							onkeydown={(e) =>
								keys(
									e,
									() => saveEdit(n.id),
									() => (editingId = null)
								)}></textarea>
						<div class="row">
							<button
								class="btn btn-sm btn-primary"
								onclick={() => saveEdit(n.id)}
								disabled={!editText.trim() || busy}>Save</button
							>
							<button class="btn btn-sm btn-ghost" onclick={() => (editingId = null)}
								>Cancel</button
							>
						</div>
					{:else}
						<span class="text selectable">{n.text}</span>
						<span class="row tools">
							<button
								class="btn btn-ghost btn-sm"
								onclick={() => {
									editingId = n.id;
									editText = n.text;
								}}>Edit</button
							>
							<button
								class="btn btn-ghost btn-sm btn-danger"
								onclick={() => remove(n.id)}
								disabled={busy}
								aria-label="Delete note"><Icon name="trash" size={13} /></button
							>
						</span>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.notes {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}
	.title {
		font-size: var(--text-sm);
		font-weight: 600;
	}
	.compose {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	li {
		display: grid;
		grid-template-columns: auto 1fr auto;
		gap: var(--space-2);
		align-items: start;
		padding: 0.25rem 0.4rem;
		border-radius: var(--radius-sm, 0.25rem);
	}
	li.near {
		background: var(--bg-hover, rgba(127, 127, 127, 0.12));
	}
	li textarea,
	li .row {
		grid-column: 2 / 4;
	}
	.text {
		font-size: var(--text-sm);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.tools {
		opacity: 0.6;
	}
	li:hover .tools {
		opacity: 1;
	}
	.small {
		font-size: var(--text-xs);
	}
</style>
