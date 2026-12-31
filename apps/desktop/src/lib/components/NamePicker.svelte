<script lang="ts">
	import { TAXONOMIC_RANKS } from '@reefchronicle/shared-types';
	import type { Identification, Taxon, TaxonomicRank } from '@reefchronicle/shared-types';
	import { resolveTaxon, searchTaxa } from '$lib/api/biology';
	import {
		alternativeChoices,
		choiceFromTaxon,
		displayName,
		exactTaxon,
		type NameChoice
	} from '$lib/naming';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';

	/** Pick the AI's other suggestions, search known names, or enter one by hand. */
	let {
		ident,
		onchoose,
		disabled = false,
		numbered = false,
		selected = null
	}: {
		ident: Identification | null;
		onchoose: (choice: NameChoice) => void;
		disabled?: boolean;
		/** Show 1, 2, 3… and let those keys choose a suggestion. */
		numbered?: boolean;
		/** Display name of the current choice, when choosing does not save at once. */
		selected?: string | null;
	} = $props();

	const uid = $props.id();
	let query = $state('');
	let results = $state<Taxon[]>([]);
	let searched = $state('');
	let looking = $state(false);
	let resolving = $state(false);
	let typedRank = $state<TaxonomicRank>('species');

	const suggestions = $derived(alternativeChoices(ident));
	const term = $derived(query.trim());

	$effect(() => {
		const q = term;
		if (q.length < 2) {
			results = [];
			searched = '';
			return;
		}
		const timer = setTimeout(async () => {
			try {
				const found = await searchTaxa(q);
				if (q !== term) return;
				results = found;
			} catch {
				if (q !== term) return;
				results = [];
			}
			searched = q;
		}, 200);
		return () => clearTimeout(timer);
	});

	/** Adds the species id and ranks when this computer already knows the name. */
	async function chooseSuggestion(c: NameChoice) {
		if (disabled || resolving) return;
		resolving = true;
		let choice = c;
		try {
			const plain = c.display_name.replace(/ sp\.$/, '').replace(/ \([a-z]+\)$/, '');
			const known = exactTaxon(plain, await searchTaxa(plain));
			if (known) {
				const full = choiceFromTaxon(known);
				choice = { ...full, common_name: full.common_name ?? c.common_name };
			}
		} catch {
			/* the name alone is still a valid choice */
		} finally {
			resolving = false;
		}
		onchoose(choice);
	}

	async function lookUp() {
		looking = true;
		const q = term;
		try {
			const taxon = await resolveTaxon(q);
			if (q !== term) return;
			if (taxon) results = [taxon];
			else ui.toast('info', `WoRMS has no match for “${q}”`, 'Check the spelling.');
		} catch (e) {
			ui.error(e, 'Could not look up the name');
		} finally {
			looking = false;
		}
	}

	function onKey(e: KeyboardEvent) {
		if (!numbered || disabled || e.metaKey || e.ctrlKey || e.altKey || e.repeat) return;
		const tag = (e.target as HTMLElement)?.tagName;
		if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
		const c = suggestions[Number(e.key) - 1];
		if (c) void chooseSuggestion(c);
	}
</script>

<svelte:window onkeydown={onKey} />

{#snippet option(c: NameChoice, onpick: () => void, key?: number)}
	<li>
		<button
			class="option"
			class:selected={selected === c.display_name}
			aria-pressed={selected == null ? undefined : selected === c.display_name}
			onclick={onpick}
			disabled={disabled || resolving}
		>
			{#if key}<kbd>{key}</kbd>{/if}
			<span class="names">
				<strong>{c.common_name ?? c.display_name}</strong>
				{#if c.common_name}<span class="muted">{c.display_name}</span>{/if}
			</span>
		</button>
	</li>
{/snippet}

<div class="picker">
	{#if suggestions.length}
		<ul aria-label="Other names the AI suggested">
			{#each suggestions as c, i (c.display_name)}
				{@render option(c, () => void chooseSuggestion(c), numbered ? i + 1 : undefined)}
			{/each}
		</ul>
	{/if}

	<div class="field">
		<label for="{uid}-q">Search names</label>
		<input
			id="{uid}-q"
			class="input"
			type="search"
			autocomplete="off"
			bind:value={query}
			placeholder="Common or scientific name"
		/>
	</div>

	{#if term.length >= 2 && searched === term}
		{#if results.length}
			<ul class="results" aria-label="Names found">
				{#each results as t (t.id)}
					{@render option(choiceFromTaxon(t), () => onchoose(choiceFromTaxon(t)))}
				{/each}
			</ul>
		{:else}
			<div class="none" role="status">
				<p class="small">
					“{term}” is not in the names saved on this computer. Check the spelling, or look
					up the scientific name online.
				</p>
				<button class="btn btn-sm" onclick={lookUp} disabled={looking || disabled}>
					{#if looking}<span class="spinner"></span>{:else}<Icon
							name="search"
							size={12}
						/>{/if}
					Look up in WoRMS
				</button>
				<div class="typed">
					<select class="select" bind:value={typedRank} aria-label="Rank of this name">
						{#each TAXONOMIC_RANKS as r (r)}<option value={r}>{r}</option>{/each}
					</select>
					<button
						class="btn btn-sm btn-ghost"
						{disabled}
						onclick={() =>
							onchoose({
								display_name: displayName(term, typedRank),
								rank: typedRank,
								common_name: null,
								aphia_id: null,
								ranks: null
							})}>Use it as typed</button
					>
				</div>
			</div>
		{/if}
	{/if}
</div>

<style>
	.picker,
	ul,
	.none {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.results {
		max-height: 16.25rem;
		overflow: auto;
	}
	.option {
		width: 100%;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-2) var(--space-3);
		text-align: left;
		font: inherit;
		color: var(--text);
		background: var(--bg-elevated);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		cursor: pointer;
	}
	.option:hover:not(:disabled) {
		border-color: var(--border-strong);
		background: var(--bg-hover);
	}
	.option:focus-visible {
		outline: none;
		box-shadow: var(--focus-ring);
	}
	.option.selected,
	.option.selected:hover:not(:disabled) {
		border-color: var(--accent);
		background: var(--accent-soft);
	}
	.option:disabled {
		opacity: 0.6;
		cursor: default;
	}
	.names {
		display: flex;
		flex-direction: column;
		min-width: 0;
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}
	strong::first-letter {
		text-transform: uppercase;
	}
	strong {
		display: block;
	}
	kbd {
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		min-width: 1.6em;
		text-align: center;
		padding: 0.1rem 0.3rem;
		border-radius: 0.25rem;
		background: var(--bg-sunken);
		color: var(--text-muted);
	}
	.small {
		font-size: var(--text-sm);
	}
	.none {
		align-items: flex-start;
		padding: var(--space-3);
		border-radius: var(--radius-md);
		background: var(--bg-sunken);
	}
	.typed {
		display: flex;
		gap: var(--space-2);
		align-items: center;
	}
	.typed .select {
		width: auto;
	}
</style>
