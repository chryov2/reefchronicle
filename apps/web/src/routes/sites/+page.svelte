<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import SiteMap from '$lib/components/SiteMap.svelte';
	import { LOCATION_PRECISION_LABELS } from '$lib/format';
	let { data }: PageProps = $props();
	const withCoords = $derived(data.sites.filter((s) => s.latitude != null));
</script>

<svelte:head><title>Dive sites · ReefChronicle</title></svelte:head>
<PageHeader
	title="Dive sites"
	eyebrow="Map"
	description="Only positions the API is allowed to show. Sensitive reef and restoration sites are withheld or rounded; nothing is published automatically."
/>
<form class="mb-4 flex gap-2" method="GET">
	<input
		class="input input-bordered w-full max-w-md"
		type="search"
		name="q"
		placeholder="Search by name or region"
		value={data.q}
	/>
	<button class="btn btn-primary">Search</button>
</form>
{#if data.sites.length === 0}
	<EmptyState
		title="No sites to show"
		description="Sites appear once divers or organizations share them."
	/>
{:else}
	{#if withCoords.length}<SiteMap sites={withCoords} focus={data.focus} />{/if}
	<ul class="mt-4 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
		{#each data.sites as s (s.id)}
			<li class="card border border-base-300 bg-base-100" id={s.id}>
				<div class="card-body p-4">
					<h2 class="font-semibold">{s.name}</h2>
					<p class="text-xs opacity-60">
						{[s.region, s.country_code].filter(Boolean).join(', ')}
					</p>
					{#if s.description}<p class="text-sm">{s.description}</p>{/if}
					<p class="text-xs opacity-60">
						{s.depth_min_m != null
							? `${s.depth_min_m}–${s.depth_max_m ?? '?'} m`
							: 'Depth range unknown'} · {LOCATION_PRECISION_LABELS[
							s.location_precision ?? 'NONE'
						]}
					</p>
					<a class="link link-primary text-sm" href="/dives?site_id={s.id}">Dives here</a>
				</div>
			</li>
		{/each}
	</ul>
{/if}
