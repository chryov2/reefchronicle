<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import TaxonFacts from '$lib/components/TaxonFacts.svelte';
	let { data }: PageProps = $props();
	const t = $derived(data.facts.taxon);
	const ranks = $derived([
		['Kingdom', t.kingdom],
		['Phylum', t.phylum],
		['Class', t.class],
		['Order', t.order],
		['Family', t.family],
		['Genus', t.genus],
		['Species', t.species]
	] as const);
</script>

<svelte:head><title>{t.scientific_name} · ReefChronicle</title></svelte:head>
<PageHeader
	title={t.scientific_name}
	eyebrow={t.common_names?.map((c) => c.name).join(', ') || 'No common name recorded'}
	description={t.authority ?? undefined}
>
	{#snippet actions()}
		{#if t.aphia_id}<a
				class="btn btn-sm"
				href="https://www.marinespecies.org/aphia.php?p=taxdetails&id={t.aphia_id}"
				target="_blank"
				rel="noopener">WoRMS record</a
			>{/if}
	{/snippet}
</PageHeader>
<div class="grid gap-6 lg:grid-cols-3">
	<div class="card border border-base-300 bg-base-100 lg:col-span-2">
		<div class="card-body p-4">
			<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Biology</h2>
			<TaxonFacts facts={data.facts.facts} attribution={data.facts.attribution} />
		</div>
	</div>
	<aside class="card border border-base-300 bg-base-100">
		<div class="card-body p-4">
			<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Classification</h2>
			<dl class="mt-2 space-y-1 text-sm">
				{#each ranks as [label, value] (label)}
					<div class="flex justify-between gap-2">
						<dt class="opacity-60">{label}</dt>
						<dd class={label === 'Genus' || label === 'Species' ? 'italic' : ''}>
							{value ?? '—'}
						</dd>
					</div>
				{/each}
			</dl>
			<p class="mt-3 text-xs opacity-60">
				Source: {t.source_provider ?? 'unknown'}{t.source_record_id
					? ` #${t.source_record_id}`
					: ''}
			</p>
		</div>
	</aside>
</div>
