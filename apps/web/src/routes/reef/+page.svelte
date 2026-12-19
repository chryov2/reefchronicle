<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Pager from '$lib/components/Pager.svelte';
	import { formatDate, titleCase } from '$lib/format';
	let { data }: PageProps = $props();
	const projectName = (id: string) => data.projects.find((p) => p.id === id)?.name ?? 'Project';
</script>

<svelte:head><title>Reef explorer · ReefChronicle</title></svelte:head>
<PageHeader
	title="Reef explorer"
	eyebrow="Persistent reef entities"
	description="Coral colonies, patches, restoration structures and landmarks followed across surveys. Each has a permanent code such as COR-0027; every observation is a separate, dated record."
/>
{#if data.anonymous}
	<EmptyState
		title="Sign in to browse reef entities"
		description="Entity locations and histories are shared with project members and researchers. Public summaries live on project pages."
	>
		<a class="btn btn-primary btn-sm" href="/login?return_to=/reef">Sign in</a>
	</EmptyState>
{:else}
	<form class="mb-4 flex gap-2" method="GET">
		<input
			class="input input-bordered w-48"
			name="code"
			placeholder="Code, e.g. COR-0001"
			value={data.code}
		/>
		<button class="btn btn-primary">Find</button>
	</form>
	{#if data.entities.length === 0}
		<EmptyState
			title="No reef entities visible to you"
			description="Entities belong to conservation projects. Join a project as a contributor or researcher to see them."
		/>
	{:else}
		<ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
			{#each data.entities as e (e.id)}
				<li class="card border border-base-300 bg-base-100 transition hover:border-primary">
					<a href="/reef/{e.id}" class="card-body p-4">
						<div class="flex items-center justify-between">
							<span class="font-mono text-sm font-bold text-secondary">{e.code}</span
							><span class="badge badge-ghost badge-xs">{titleCase(e.kind)}</span>
						</div>
						<h2 class="font-semibold">{e.name ?? 'Unnamed'}</h2>
						<p class="line-clamp-2 text-sm opacity-70">{e.description ?? ''}</p>
						<p class="text-xs opacity-60">
							{projectName(e.project_id)} · first seen {formatDate(
								e.first_observed_at
							)}{e.depth_m != null ? ` · ${e.depth_m} m` : ''} · {titleCase(e.status)}
						</p>
					</a>
				</li>
			{/each}
		</ul>
		<Pager nextCursor={data.nextCursor} />
	{/if}
{/if}
