<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import Stat from '$lib/components/Stat.svelte';
	import { LOCATION_PRECISION_LABELS, formatDate, titleCase } from '$lib/format';
	let { data }: PageProps = $props();
	const p = $derived(data.project);
</script>

<svelte:head><title>{p.name} · ReefChronicle</title></svelte:head>
<PageHeader
	title={p.name}
	eyebrow={data.org ? `${data.org.name} · ${titleCase(data.org.kind)}` : 'Project'}
	description={p.description ?? undefined}
>
	{#snippet actions()}
		<span class="badge badge-ghost">{titleCase(p.status)}</span>
		{#if data.org?.donation_url}<a
				class="btn btn-sm btn-secondary"
				href={data.org.donation_url}
				target="_blank"
				rel="noopener">Support this organization ↗</a
			>{/if}
		{#if data.org}<a class="btn btn-sm" href="/orgs/{data.org.slug}">Organization</a>{/if}
	{/snippet}
</PageHeader>

{#if data.impact}
	<section class="mb-8">
		<h2 class="mb-3 text-sm font-semibold tracking-wide uppercase opacity-70">
			Impact (reviewed records only)
		</h2>
		<div class="grid grid-cols-2 gap-3 md:grid-cols-4 lg:grid-cols-7">
			<Stat label="Contributors" value={data.impact.contributors ?? 0} />
			<Stat label="Contributed dives" value={data.impact.contributed_dives} />
			<Stat label="Observations" value={data.impact.contributed_observations} />
			<Stat label="Plots documented" value={data.impact.plots_documented} />
			<Stat label="Repeat observations" value={data.impact.repeat_observations} />
			<Stat label="Reviewed" value={data.impact.reviewed_observations} />
			<Stat label="Used by partners" value={data.impact.observations_used_by_partners} />
		</div>
	</section>
{/if}

<div class="grid gap-6 lg:grid-cols-3">
	<section class="lg:col-span-2">
		<h2 class="mb-3 text-lg font-semibold">Monitoring plots</h2>
		{#if data.plots.length === 0}
			<p class="text-sm opacity-70">
				{data.user
					? 'No plots visible to you.'
					: 'Plot details are shared with project members. Sign in to see them.'}
			</p>
		{:else}
			<ul class="space-y-2">
				{#each data.plots as pl (pl.id)}
					<li class="card border border-base-300 bg-base-100">
						<div class="card-body p-4">
							<div class="flex items-center justify-between">
								<h3 class="font-semibold">
									<span class="font-mono text-secondary">{pl.code}</span>
									{pl.name ?? ''}
								</h3>
								<span class="text-xs opacity-60"
									>{pl.depth_min_m ?? '?'}–{pl.depth_max_m ?? '?'} m</span
								>
							</div>
							<p class="text-sm opacity-80">{pl.description ?? ''}</p>
							<p class="text-xs opacity-60">
								{LOCATION_PRECISION_LABELS[pl.location_precision ?? 'NONE']}{pl
									.landmarks?.length
									? ` · landmarks: ${pl.landmarks.map((l) => l.name).join(', ')}`
									: ''}
							</p>
							<a class="link link-primary text-sm" href="/reef?project_id={p.id}"
								>Reef entities in this project</a
							>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
		{#if data.entities.length}
			<h2 class="mt-8 mb-3 text-lg font-semibold">Tracked reef entities</h2>
			<ul class="grid gap-2 sm:grid-cols-2">
				{#each data.entities as e (e.id)}
					<li>
						<a
							class="flex items-center justify-between rounded-box border border-base-300 bg-base-100 p-3 hover:border-primary"
							href="/reef/{e.id}"
							><span
								><span class="font-mono text-sm font-bold text-secondary"
									>{e.code}</span
								>
								{e.name ?? ''}</span
							><span class="text-xs opacity-60"
								>{formatDate(e.first_observed_at)}</span
							></a
						>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
	<aside class="space-y-4">
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4 text-sm">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Details</h2>
				<dl class="mt-2 space-y-1">
					<div class="flex justify-between">
						<dt class="opacity-60">Started</dt>
						<dd>{formatDate(p.started_on)}</dd>
					</div>
					<div class="flex justify-between">
						<dt class="opacity-60">Ended</dt>
						<dd>{p.ended_on ? formatDate(p.ended_on) : 'Ongoing'}</dd>
					</div>
					<div class="flex justify-between">
						<dt class="opacity-60">Contributions</dt>
						<dd>{p.accepts_contributions ? 'Open' : 'Closed'}</dd>
					</div>
					<div class="flex justify-between">
						<dt class="opacity-60">Location policy</dt>
						<dd class="text-right">{titleCase(p.location_visibility ?? 'PRIVATE')}</dd>
					</div>
				</dl>
			</div>
		</div>
		{#if data.sites.length}
			<div class="card border border-base-300 bg-base-100">
				<div class="card-body p-4 text-sm">
					<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Sites</h2>
					<ul class="mt-2 space-y-1">
						{#each data.sites as s (s.id)}<li>
								<a class="link-hover" href="/sites?focus={s.id}">{s.name}</a>
								<span class="text-xs opacity-60">{s.region ?? ''}</span>
							</li>{/each}
					</ul>
				</div>
			</div>
		{/if}
	</aside>
</div>
