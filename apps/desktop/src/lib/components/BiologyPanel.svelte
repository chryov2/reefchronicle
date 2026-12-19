<script lang="ts">
	import type { TaxonProfile } from '@reefchronicle/shared-types';
	import { FACT_FIELDS, FACT_FIELD_LABELS, type FactField } from '@reefchronicle/shared-types';
	import { biologyForName } from '$lib/api/biology';
	import Icon from './Icon.svelte';

	/**
	 * Sourced biology for a name. Every statement names its provider; fields without a
	 * sourced fact are shown as Unknown. Nothing here is generated.
	 */
	let { name, aphiaId = null }: { name: string; aphiaId?: number | null } = $props();

	let profile = $state<TaxonProfile | null>(null);
	let loading = $state(false);
	let error = $state<string | null>(null);
	let notFound = $state(false);
	let showAll = $state(false);

	$effect(() => {
		const n = name;
		const a = aphiaId;
		loading = true;
		error = null;
		notFound = false;
		profile = null;
		biologyForName(n, a, true)
			.then((p) => {
				profile = p;
				notFound = p === null;
			})
			.catch((e) => (error = e instanceof Error ? e.message : String(e)))
			.finally(() => (loading = false));
	});

	const english = $derived(
		profile?.taxon.common_names.filter((c) => c.language === 'eng').map((c) => c.name) ?? []
	);
	const factsFor = (field: FactField) => profile?.facts.filter((f) => f.field === field) ?? [];
	const visibleFields = $derived(FACT_FIELDS.filter((f) => showAll || factsFor(f).length > 0));
	const unknownCount = $derived(FACT_FIELDS.filter((f) => factsFor(f).length === 0).length);
	const lineage = $derived(
		profile
			? [
					profile.taxon.kingdom,
					profile.taxon.phylum,
					profile.taxon.class,
					profile.taxon.order,
					profile.taxon.family,
					profile.taxon.genus
				].filter(Boolean)
			: []
	);
</script>

<section class="biology">
	<h4>Biology</h4>
	{#if loading}
		<p class="row small muted"><span class="spinner"></span> Looking up {name} in WoRMS…</p>
	{:else if error}
		<p class="small warn">
			<Icon name="warning" size={12} /> Could not reach the taxonomy providers ({error}).
			Cached data is shown when available.
		</p>
	{:else if notFound}
		<p class="small muted">
			No WoRMS record found for “{name}”. Biological information is unknown.
		</p>
	{:else if profile}
		<div class="head">
			<div>
				<div class="sci">
					<em>{profile.taxon.scientific_name}</em>
					{#if profile.taxon.authority}<span class="faint">
							{profile.taxon.authority}</span
						>{/if}
				</div>
				{#if english.length}<div class="small">{english.slice(0, 3).join(' · ')}</div>{/if}
				{#if lineage.length}<div class="lineage faint">{lineage.join(' › ')}</div>{/if}
			</div>
			{#if profile.taxon.status && profile.taxon.status !== 'accepted'}
				<span class="badge badge-warning">{profile.taxon.status}</span>
			{/if}
		</div>
		{#if profile.offline}
			<p class="tiny warn">
				Offline: showing cached facts{profile.taxon.facts_retrieved_at
					? ` from ${new Date(profile.taxon.facts_retrieved_at).toLocaleDateString()}`
					: ''}.
			</p>
		{/if}

		<dl class="facts">
			{#each visibleFields as field (field)}
				{@const facts = factsFor(field)}
				<dt>{FACT_FIELD_LABELS[field]}</dt>
				<dd>
					{#if facts.length === 0}
						<span class="unknown">Unknown</span>
					{:else}
						{#each facts as f (f.id)}
							<p class="fact">
								{f.value_text}
								<span class="source">
									— {f.source_provider}{#if f.source_url}
										<a href={f.source_url} target="_blank" rel="noreferrer"
											>record</a
										>{/if}
									{#if f.license}<span title="License">· {f.license}</span>{/if}
								</span>
							</p>
						{/each}
					{/if}
				</dd>
			{/each}
		</dl>
		{#if unknownCount > 0}
			<button class="btn btn-ghost btn-sm" onclick={() => (showAll = !showAll)}>
				{showAll ? 'Hide' : 'Show'}
				{unknownCount} unknown field{unknownCount === 1 ? '' : 's'}
			</button>
		{/if}
		<p class="tiny faint attribution">
			{#each profile.attribution as line, i (i)}<span>{line}</span>{/each}
			{#if profile.taxon.citation}<span>{profile.taxon.citation}</span>{/if}
		</p>
	{/if}
</section>

<style>
	.biology {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.head {
		display: flex;
		justify-content: space-between;
		gap: var(--space-2);
		align-items: flex-start;
	}
	.sci {
		font-size: var(--text-md);
	}
	.lineage {
		font-size: var(--text-xs);
	}
	.small {
		font-size: var(--text-sm);
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.warn {
		color: var(--warning);
	}
	.facts {
		margin: 0;
		display: grid;
		grid-template-columns: 1fr;
		gap: 0.35rem;
		font-size: var(--text-sm);
	}
	.facts dt {
		font-weight: 600;
		color: var(--text-muted);
		font-size: var(--text-xs);
		text-transform: uppercase;
		letter-spacing: 0.05em;
		margin-top: 0.25rem;
	}
	.facts dd {
		margin: 0;
	}
	.unknown {
		color: var(--text-faint);
		font-style: italic;
	}
	.fact {
		margin: 0 0 0.25rem;
	}
	.source {
		display: block;
		font-size: var(--text-xs);
		color: var(--text-faint);
	}
	.source a {
		margin-left: 0.25rem;
	}
	.attribution {
		display: flex;
		flex-direction: column;
		gap: 2px;
		overflow-wrap: anywhere;
	}
</style>
