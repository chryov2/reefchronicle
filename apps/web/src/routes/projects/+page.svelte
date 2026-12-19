<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Pager from '$lib/components/Pager.svelte';
	import { formatDate, titleCase } from '$lib/format';
	let { data }: PageProps = $props();
	const org = (id: string) => data.orgs.find((o) => o?.id === id);
</script>

<svelte:head><title>Conservation projects · ReefChronicle</title></svelte:head>
<PageHeader
	title="Conservation projects"
	eyebrow="Reef monitoring"
	description="Programs that follow reef sites and individual colonies over time. Recreational divers can contribute observations when their dives overlap a monitoring plot."
/>
{#if data.projects.length === 0}
	<EmptyState title="No public projects yet" />
{:else}
	<ul class="grid gap-3 md:grid-cols-2">
		{#each data.projects as p (p.id)}
			<li class="card border border-base-300 bg-base-100 transition hover:border-primary">
				<a href="/projects/{p.id}" class="card-body p-4">
					<div class="flex items-center justify-between">
						<h2 class="font-semibold">{p.name}</h2>
						<span class="badge badge-ghost badge-sm">{titleCase(p.status)}</span>
					</div>
					<p class="text-xs opacity-60">
						{org(p.org_id)?.name ?? ''}{p.started_on
							? ` · since ${formatDate(p.started_on)}`
							: ''}{p.accepts_contributions ? ' · accepting contributions' : ''}
					</p>
					<p class="line-clamp-3 text-sm opacity-80">{p.description}</p>
				</a>
			</li>
		{/each}
	</ul>
	<Pager nextCursor={data.nextCursor} />
{/if}
