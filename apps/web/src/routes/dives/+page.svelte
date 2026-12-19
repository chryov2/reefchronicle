<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Pager from '$lib/components/Pager.svelte';
	import {
		LOCATION_PRECISION_LABELS,
		VISIBILITY_LABELS,
		formatDate,
		formatDepth,
		formatDuration
	} from '$lib/format';
	let { data }: PageProps = $props();
</script>

<svelte:head><title>Dives · ReefChronicle</title></svelte:head>
<PageHeader
	title={data.mine ? 'My dives' : 'Shared dives'}
	eyebrow="Dive library"
	description={data.mine
		? 'Dives synchronized from your desktop, with whatever visibility you chose.'
		: 'Dives that divers chose to share. Locations may be approximate.'}
>
	{#snippet actions()}
		{#if data.user}
			<div class="join">
				<a class="btn btn-sm join-item {data.mine ? '' : 'btn-active'}" href="/dives"
					>Shared</a
				>
				<a
					class="btn btn-sm join-item {data.mine ? 'btn-active' : ''}"
					href="/dives?mine=1"
					data-testid="my-dives">Mine</a
				>
			</div>
		{/if}
	{/snippet}
</PageHeader>

{#if data.dives.length === 0}
	<EmptyState
		title={data.mine ? 'No dives synchronized yet' : 'No shared dives yet'}
		description={data.mine
			? 'Import footage in the desktop app and sync to see dives here.'
			: 'Divers decide what to share; most footage stays private on their computers.'}
	/>
{:else}
	<ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
		{#each data.dives as d (d.id)}
			<li class="card border border-base-300 bg-base-100 transition hover:border-primary">
				<a href="/dives/{d.id}" class="card-body p-4">
					<div class="flex items-baseline justify-between gap-2">
						<h2 class="font-semibold">
							#{d.dive_number ?? '—'} · {d.site_name ?? 'Unnamed site'}
						</h2>
						<span class="text-xs opacity-60">{formatDate(d.started_at)}</span>
					</div>
					<p class="text-xs opacity-70">
						{formatDepth(d.max_depth_m)} max · {formatDuration(
							d.duration_s
						)}{d.water_temp_c != null ? ` · ${d.water_temp_c} °C` : ''}
					</p>
					<div class="mt-1 flex flex-wrap gap-1">
						<span class="badge badge-ghost badge-xs"
							>{VISIBILITY_LABELS[d.visibility] ?? d.visibility}</span
						>
						{#if d.location_precision}<span class="badge badge-ghost badge-xs"
								>{LOCATION_PRECISION_LABELS[d.location_precision]}</span
							>{/if}
					</div>
				</a>
			</li>
		{/each}
	</ul>
	<Pager nextCursor={data.nextCursor} />
{/if}
