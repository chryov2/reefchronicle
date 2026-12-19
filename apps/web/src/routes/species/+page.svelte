<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Pager from '$lib/components/Pager.svelte';
	let { data }: PageProps = $props();
</script>

<svelte:head><title>Species explorer · ReefChronicle</title></svelte:head>
<PageHeader
	title="Species explorer"
	eyebrow="Marine life"
	description="Taxa known to ReefChronicle, with biological facts cited from WoRMS and OBIS. Anything we cannot source is shown as UNKNOWN."
/>
<form class="mb-6 flex gap-2" method="GET">
	<input
		class="input input-bordered w-full max-w-md"
		type="search"
		name="q"
		placeholder="Search scientific or common name"
		value={data.q}
	/>
	<button class="btn btn-primary">Search</button>
</form>
{#if data.taxa.length === 0}
	<EmptyState
		title={data.q ? `No taxa match “${data.q}”` : 'No taxa cached yet'}
		description="Taxa are added when divers identify sightings. Scientific names are resolved against WoRMS."
	/>
{:else}
	<ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
		{#each data.taxa as t (t.id)}
			<li class="card border border-base-300 bg-base-100 transition hover:border-primary">
				<a href="/species/{t.id}" class="card-body p-4">
					<h2 class="font-semibold italic">{t.scientific_name}</h2>
					<p class="text-sm">{t.common_names?.[0]?.name ?? 'No common name recorded'}</p>
					<p class="text-xs opacity-60">
						{[t.phylum, t.class, t.order, t.family].filter(Boolean).join(' › ')}
					</p>
					<p class="text-xs opacity-60">
						{t.rank}{t.aphia_id ? ` · AphiaID ${t.aphia_id}` : ''}
					</p>
				</a>
			</li>
		{/each}
	</ul>
	<Pager nextCursor={data.nextCursor} />
{/if}
