<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import Stat from '$lib/components/Stat.svelte';
	import { formatDate, titleCase } from '$lib/format';
	let { data }: PageProps = $props();
	const o = $derived(data.org);
</script>

<svelte:head><title>{o.name} · ReefChronicle</title></svelte:head>
<PageHeader
	title={o.name}
	eyebrow="{titleCase(o.kind)}{o.country_code ? ` · ${o.country_code}` : ''}"
	description={o.description ?? undefined}
>
	{#snippet actions()}
		{#if o.website_url}<a class="btn btn-sm" href={o.website_url} target="_blank" rel="noopener"
				>Website ↗</a
			>{/if}
		{#if o.donation_url}<a
				class="btn btn-sm btn-secondary"
				href={o.donation_url}
				target="_blank"
				rel="noopener">Donate ↗</a
			>{/if}
	{/snippet}
</PageHeader>
{#if o.donation_url}<p class="mb-6 text-xs opacity-60">
		Donations go to the organization's own donation system. ReefChronicle does not process
		payments.
	</p>{/if}

{#if data.admin}
	<section class="mb-8">
		<h2 class="mb-3 text-lg font-semibold">Dashboard</h2>
		<div class="grid grid-cols-3 gap-3">
			<Stat label="Projects" value={data.projects.length} />
			<Stat label="Members" value={data.members.length} />
			<Stat
				label="Contributions awaiting review"
				value={data.pending.length}
				hint="Consented dives from recreational divers"
			/>
		</div>
		{#if data.pending.length}
			<div class="mt-4 overflow-x-auto rounded-box border border-base-300 bg-base-100">
				<table class="table table-sm">
					<thead
						><tr
							><th>Consented</th><th>Dive</th><th>Project</th><th>Observations</th><th
							></th></tr
						></thead
					>
					<tbody>
						{#each data.pending as c (c.id)}
							<tr
								><td>{formatDate(c.consented_at)}</td><td
									><a class="link link-primary" href="/dives/{c.dive_id}"
										>Open dive</a
									></td
								><td
									><a class="link-hover" href="/projects/{c.project_id}"
										>Project</a
									></td
								><td>{c.observation_ids?.length ?? 0}</td><td
									><a class="btn btn-xs" href="/review">Review queue</a></td
								></tr
							>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</section>
{/if}

<div class="grid gap-6 lg:grid-cols-3">
	<section class="lg:col-span-2">
		<h2 class="mb-3 text-lg font-semibold">Projects</h2>
		{#if data.projects.length === 0}<p class="text-sm opacity-70">No projects yet.</p>{:else}
			<ul class="grid gap-3 sm:grid-cols-2">
				{#each data.projects as p (p.id)}
					<li class="card border border-base-300 bg-base-100 hover:border-primary">
						<a href="/projects/{p.id}" class="card-body p-4"
							><h3 class="font-semibold">{p.name}</h3>
							<p class="line-clamp-2 text-sm opacity-70">{p.description}</p>
							<span class="badge badge-ghost badge-xs">{titleCase(p.status)}</span></a
						>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
	<aside>
		<h2 class="mb-3 text-lg font-semibold">Members</h2>
		{#if !data.member}
			<p class="text-sm opacity-70">Member list is visible to members.</p>
		{:else if data.members.length === 0}
			<p class="text-sm opacity-70">No members listed.</p>
		{:else}
			<ul class="space-y-1 text-sm">
				{#each data.members as m (m.id)}<li
						class="flex items-center justify-between rounded-box border border-base-300 bg-base-100 px-3 py-2"
					>
						<span>{m.user?.display_name ?? m.user_id}</span><span
							class="badge badge-ghost badge-xs">{titleCase(m.role)}</span
						>
					</li>{/each}
			</ul>
		{/if}
	</aside>
</div>
