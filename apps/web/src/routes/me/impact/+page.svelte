<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import Stat from '$lib/components/Stat.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import { formatDate, titleCase } from '$lib/format';
	let { data }: PageProps = $props();
	const stats = $derived([
		['Contributed dives', data.impact.contributed_dives, 'Dives you offered to a project'],
		[
			'Contributed observations',
			data.impact.contributed_observations,
			'Reef observations attached to your dives'
		],
		['Plots documented', data.impact.plots_documented, 'Distinct monitoring plots you covered'],
		[
			'Repeat observations',
			data.impact.repeat_observations,
			'Colonies seen again on later dives'
		],
		[
			'Reviewed observations',
			data.impact.reviewed_observations,
			'Checked by a project reviewer'
		],
		[
			'Used by partners',
			data.impact.observations_used_by_partners,
			'Marked as used in monitoring work'
		]
	] as const);
</script>

<svelte:head><title>My impact · ReefChronicle</title></svelte:head>
<PageHeader
	title="My conservation impact"
	eyebrow="Citizen science"
	description="Counted from reviewed records only. Numbers never include unreviewed AI output as scientific contribution."
/>
<div class="grid grid-cols-2 gap-3 md:grid-cols-3">
	{#each stats as [label, value, hint] (label)}<Stat {label} {value} {hint} />{/each}
</div>
<h2 class="mt-8 mb-3 text-lg font-semibold">Contributions</h2>
{#if data.contributions.length === 0}
	<EmptyState
		title="No contributions yet"
		description="When a dive overlaps a project's monitoring plot, the desktop app offers to contribute your observations. Consent is always explicit."
	/>
{:else}
	<div class="overflow-x-auto rounded-box border border-base-300 bg-base-100">
		<table class="table table-sm">
			<thead
				><tr
					><th>Dive</th><th>Project</th><th>Status</th><th>Consented</th><th
						>Review note</th
					><th>How it was used</th></tr
				></thead
			>
			<tbody>
				{#each data.contributions as c (c.id)}
					<tr>
						<td><a class="link link-primary" href="/dives/{c.dive_id}">Dive</a></td>
						<td><a class="link-hover" href="/projects/{c.project_id}">Project</a></td>
						<td
							><span
								class="badge badge-sm {c.status === 'USED'
									? 'badge-success'
									: c.status === 'REVIEWED'
										? 'badge-info'
										: 'badge-ghost'}">{titleCase(c.status)}</span
							></td
						>
						<td>{formatDate(c.consented_at)}</td>
						<td class="max-w-xs text-xs opacity-80">{c.review_note || '—'}</td>
						<td class="max-w-xs text-xs opacity-80">{c.usage_note || '—'}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
{/if}
