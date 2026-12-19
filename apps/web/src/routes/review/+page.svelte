<script lang="ts">
	import { enhance } from '$app/forms';
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import VerificationBadge from '$lib/components/VerificationBadge.svelte';
	import { formatDate, formatPercent, formatTimecode, titleCase } from '$lib/format';
	let { data, form }: PageProps = $props();
	const entity = (id: string) => data.entities.find((e) => e?.id === id);
</script>

<svelte:head><title>Review queue · ReefChronicle</title></svelte:head>
<PageHeader
	title="Review queue"
	eyebrow="For reviewers and researchers"
	description="Unverified AI claims waiting for a human decision. Decisions are appended to the record's history; the original AI proposal stays visible."
/>
{#if form?.error}<div class="alert alert-error mb-4 text-sm" role="alert">{form.error}</div>{/if}
{#if form?.ok}<div class="alert alert-success mb-4 text-sm" role="status">
		Decision recorded.
	</div>{/if}

<section class="mb-8">
	<h2 class="mb-3 text-lg font-semibold">
		Coral match proposals <span class="badge badge-ghost">{data.proposals.length}</span>
	</h2>
	{#if data.proposals.length === 0}
		<EmptyState title="No open match proposals" />
	{:else}
		<ul class="space-y-3">
			{#each data.proposals as p (p.id)}
				{@const ent = entity(p.candidate_entity_id)}
				<li class="card border border-base-300 bg-base-100">
					<div class="card-body gap-3 p-4 md:flex-row md:items-center">
						<div class="min-w-0 flex-1">
							<p class="text-sm">
								Observation <a
									class="link link-primary"
									href="/reef/{p.candidate_entity_id}">↗</a
								>
								may be
								<strong class="font-mono text-secondary">{ent?.code ?? '…'}</strong>
								{ent?.name ?? ''}
								<span class="badge badge-ghost badge-xs">rank {p.rank}</span>
							</p>
							<p class="text-xs opacity-60">
								Overall {p.overall_score}/100 · {titleCase(p.method)} · visual {formatPercent(
									p.components?.visual
								)} · shape {formatPercent(p.components?.shape)} · taxonomy {formatPercent(
									p.components?.taxonomy
								)} · plot {formatPercent(p.components?.plot)} · depth {formatPercent(
									p.components?.depth
								)}
							</p>
						</div>
						<form
							method="POST"
							action="?/decide"
							use:enhance
							class="flex flex-wrap gap-2"
						>
							<input type="hidden" name="id" value={p.id} />
							<input
								class="input input-bordered input-sm w-40"
								name="rationale"
								placeholder="Rationale"
							/>
							<button class="btn btn-sm btn-success" name="decision" value="CONFIRMED"
								>Confirm</button
							>
							<button
								class="btn btn-sm btn-error btn-outline"
								name="decision"
								value="REJECTED">Reject</button
							>
						</form>
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</section>

<section class="mb-8">
	<h2 class="mb-3 text-lg font-semibold">
		Unverified identifications <span class="badge badge-ghost">{data.encounters.length}</span>
	</h2>
	{#if data.encounters.length === 0}
		<EmptyState title="Nothing to review" />
	{:else}
		<ul class="space-y-3">
			{#each data.encounters as e (e.id)}
				<li class="card border border-base-300 bg-base-100">
					<div class="card-body gap-3 p-4 md:flex-row md:items-center">
						<div class="min-w-0 flex-1">
							<p class="text-sm">
								<a class="link link-primary" href="/encounters/{e.id}"
									>{e.identification?.display_name ?? titleCase(e.category)}</a
								>
								· {titleCase(e.kind)} · {formatTimecode(e.start_s)}
								<VerificationBadge state={e.verification_state} size="xs" />
							</p>
							<p class="text-xs opacity-60">
								{e.identification
									? `Proposed ${e.identification.display_rank} by ${e.identification.source}`
									: 'No identification'} · {formatDate(e.created_at)}
							</p>
						</div>
						<form
							method="POST"
							action="?/reviewEncounter"
							use:enhance
							class="flex flex-wrap gap-2"
						>
							<input type="hidden" name="id" value={e.id} />
							<input
								class="input input-bordered input-sm w-40"
								name="rationale"
								placeholder="Rationale"
							/>
							<button
								class="btn btn-sm btn-success"
								name="to_state"
								value="EXPERT_VERIFIED">Verify</button
							>
							<button
								class="btn btn-sm btn-error btn-outline"
								name="to_state"
								value="REJECTED">Reject</button
							>
						</form>
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</section>

<section>
	<h2 class="mb-3 text-lg font-semibold">
		Unverified observations <span class="badge badge-ghost">{data.observations.length}</span>
	</h2>
	{#if data.observations.length === 0}
		<EmptyState title="No unverified observations" />
	{:else}
		<ul class="space-y-2 text-sm">
			{#each data.observations as o (o.id)}
				<li
					class="flex items-center justify-between rounded-box border border-base-300 bg-base-100 px-3 py-2"
				>
					<span>{formatDate(o.observed_at)} · {o.coverage_note ?? ''}</span
					>{#if o.entity_id}<a class="link link-primary" href="/reef/{o.entity_id}"
							>Open entity history</a
						>{:else}<span class="opacity-60">Unmatched</span>{/if}
				</li>
			{/each}
		</ul>
	{/if}
</section>
