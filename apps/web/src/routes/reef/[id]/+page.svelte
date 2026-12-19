<script lang="ts">
	import { enhance } from '$app/forms';
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import VerificationBadge from '$lib/components/VerificationBadge.svelte';
	import {
		CONDITION_FLAGS,
		formatDate,
		formatDateTime,
		formatPercent,
		titleCase
	} from '$lib/format';
	let { data, form }: PageProps = $props();
	const ent = $derived(data.history.entity);
	const obs = $derived(data.observations);
	const byId = (id: string | null) => obs.find((o) => o.observation.id === id) ?? null;
	const left = $derived(byId(data.left));
	const right = $derived(byId(data.right));
	const canReview = $derived(
		data.user?.memberships.some((m) =>
			['REVIEWER', 'RESEARCHER', 'ORG_ADMIN'].includes(m.role)
		) ?? false
	);
	const flags = (
		c: Record<string, { flag?: boolean; note?: string } | undefined> | null | undefined
	) =>
		CONDITION_FLAGS.filter((f) => c?.[f.key]?.flag).map((f) => ({
			...f,
			note: c?.[f.key]?.note
		}));
</script>

<svelte:head><title>{ent.code} · Reef history · ReefChronicle</title></svelte:head>
<PageHeader
	title="{ent.code} · {ent.name ?? titleCase(ent.kind)}"
	eyebrow="{titleCase(ent.kind)}{data.plot
		? ` · plot ${data.plot.code} ${data.plot.name ?? ''}`
		: ''}"
	description={ent.description ?? undefined}
>
	{#snippet actions()}
		{#if data.taxon}<a class="badge badge-outline italic" href="/species/{data.taxon.id}"
				>{data.taxon.scientific_name}</a
			>{/if}
		<span class="badge badge-ghost">{titleCase(ent.status)}</span>
	{/snippet}
</PageHeader>

<div class="alert mb-6 text-sm" role="note">
	<span
		><strong>Coverage, not condition.</strong>
		{data.history.coverage.observation_count} observation{data.history.coverage
			.observation_count === 1
			? ''
			: 's'} between {formatDate(data.history.coverage.first_observed_at)} and {formatDate(
			data.history.coverage.last_observed_at
		)}. {data.history.coverage.note}</span
	>
</div>

<section class="mb-8">
	<h2 class="mb-3 text-lg font-semibold">Side-by-side comparison</h2>
	{#if obs.length < 1}
		<p class="text-sm opacity-70">No observations yet.</p>
	{:else}
		<form method="GET" class="mb-3 flex flex-wrap gap-2 text-sm">
			<label class="flex items-center gap-2"
				>Left
				<select class="select select-bordered select-sm" name="left" value={data.left}>
					{#each obs as o (o.observation.id)}<option value={o.observation.id}
							>{formatDate(o.observation.observed_at)}</option
						>{/each}
				</select>
			</label>
			<label class="flex items-center gap-2"
				>Right
				<select class="select select-bordered select-sm" name="right" value={data.right}>
					{#each obs as o (o.observation.id)}<option value={o.observation.id}
							>{formatDate(o.observation.observed_at)}</option
						>{/each}
				</select>
			</label>
			<button class="btn btn-sm">Compare</button>
		</form>
		<div class="grid gap-4 md:grid-cols-2">
			{#each [left, right] as side, i (i)}
				<div class="card border border-base-300 bg-base-100">
					{#if side}
						<div
							class="flex aspect-video items-center justify-center overflow-hidden rounded-t-box bg-neutral"
						>
							{#if side.thumbnail_url}<img
									src={side.thumbnail_url}
									alt="Observation {formatDate(side.observation.observed_at)}"
									class="h-full w-full object-contain"
								/>{:else}<span
									class="p-6 text-center text-xs text-neutral-content/70"
									>No shared image for this observation</span
								>{/if}
						</div>
						<div class="card-body p-4">
							<div class="flex items-center justify-between">
								<strong>{formatDate(side.observation.observed_at)}</strong
								><VerificationBadge
									state={side.observation.verification_state}
									size="xs"
								/>
							</div>
							<p class="text-xs opacity-60">
								{side.observation.depth_m != null
									? `${side.observation.depth_m} m (${titleCase(side.observation.depth_source ?? 'unknown')})`
									: 'Depth unknown'}{side.observation.coverage_note
									? ` · ${side.observation.coverage_note}`
									: ''}
							</p>
							{#if flags(side.observation.condition as never).length}
								<ul class="mt-1 flex flex-wrap gap-1">
									{#each flags(side.observation.condition as never) as f (f.key)}<li
											class="badge badge-warning badge-sm"
											title={f.note}
										>
											{f.label}
										</li>{/each}
								</ul>
							{:else}
								<p class="text-xs opacity-60">No condition flags recorded.</p>
							{/if}
							{#if side.observation.notes}<p class="mt-1 text-sm">
									{side.observation.notes}
								</p>{/if}
						</div>
					{:else}
						<div class="card-body p-4 text-sm opacity-60">Choose an observation.</div>
					{/if}
				</div>
			{/each}
		</div>
		<p class="mt-2 text-xs opacity-60">
			Images are uncalibrated. Apparent size differences are not measurements; growth or loss
			can only be noted as an observer's impression.
		</p>
	{/if}
</section>

<div class="grid gap-6 lg:grid-cols-3">
	<section class="lg:col-span-2">
		<h2 class="mb-3 text-lg font-semibold">Chronology</h2>
		{#if form?.error}<div class="alert alert-error mb-3 text-sm" role="alert">
				{form.error}
			</div>{/if}
		{#if form?.ok}<div class="alert alert-success mb-3 text-sm" role="status">
				Review recorded.
			</div>{/if}
		<ol class="relative space-y-4 border-l border-base-300 pl-5">
			{#each obs as o (o.observation.id)}
				<li class="relative">
					<span
						class="absolute top-1.5 -left-[1.6rem] h-3 w-3 rounded-full border-2 border-base-100 bg-secondary"
						aria-hidden="true"
					></span>
					<div class="card border border-base-300 bg-base-100">
						<div class="card-body p-4">
							<div class="flex flex-wrap items-center justify-between gap-2">
								<strong>{formatDateTime(o.observation.observed_at)}</strong>
								<VerificationBadge
									state={o.observation.verification_state}
									size="xs"
								/>
							</div>
							{#if o.identification}
								<p class="text-sm">
									Identified as <em>{o.identification.display_name}</em>
									<VerificationBadge
										state={o.identification.verification_state}
										size="xs"
									/>
								</p>
							{/if}
							{#if o.match}
								<p class="text-sm">
									Match to {ent.code}:
									<strong>{o.match.overall_score}/100</strong>
									({titleCase(o.match.method)}, {titleCase(o.match.status)})
									<span class="block text-xs opacity-60"
										>visual {formatPercent(o.match.components?.visual)} · shape {formatPercent(
											o.match.components?.shape
										)} · taxonomy {formatPercent(o.match.components?.taxonomy)} ·
										plot {formatPercent(o.match.components?.plot)} · depth {formatPercent(
											o.match.components?.depth
										)}</span
									>
								</p>
							{/if}
							{#if o.proposals.length > 1}
								<p class="text-xs opacity-60">
									{o.proposals.length} candidate matches were proposed for this observation.
								</p>
							{/if}
							{#if o.reviews.length}
								<ul class="mt-1 space-y-1 text-xs">
									{#each o.reviews as r (r.id)}<li>
											<VerificationBadge state={r.to_state} size="xs" />
											{r.rationale ?? ''}
											<span class="opacity-60"
												>{formatDate(r.created_at)}</span
											>
										</li>{/each}
								</ul>
							{/if}
							{#if canReview}
								<details class="mt-2">
									<summary class="cursor-pointer text-xs text-primary"
										>Review this observation</summary
									>
									<form
										method="POST"
										action="?/review"
										use:enhance
										class="mt-2 flex flex-wrap gap-2"
									>
										<input
											type="hidden"
											name="observation_id"
											value={o.observation.id}
										/>
										<select
											class="select select-bordered select-sm"
											name="to_state"
											><option value="EXPERT_VERIFIED">Verify</option><option
												value="COMMUNITY_REVIEWED"
												>Community reviewed</option
											><option value="REJECTED">Reject</option></select
										>
										<input
											class="input input-bordered input-sm flex-1"
											name="rationale"
											placeholder="Rationale"
										/>
										<button class="btn btn-sm btn-secondary">Save</button>
									</form>
								</details>
							{/if}
						</div>
					</div>
				</li>
			{/each}
		</ol>
	</section>
	<aside class="space-y-6">
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">
					Taxonomy history
				</h2>
				{#if data.history.taxonomy_history.length === 0}
					<p class="mt-2 text-xs opacity-70">No identifications recorded.</p>
				{:else}
					<ul class="mt-2 space-y-1 text-xs">
						{#each data.history.taxonomy_history as t (t.id)}<li>
								<em>{t.display_name}</em> · {t.source} · <VerificationBadge
									state={t.verification_state}
									size="xs"
								/> <span class="opacity-60">{formatDate(t.created_at)}</span>
							</li>{/each}
					</ul>
				{/if}
			</div>
		</div>
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">
					Entity reviews
				</h2>
				{#if data.history.entity_reviews.length === 0}
					<p class="mt-2 text-xs opacity-70">None yet.</p>
				{:else}
					<ul class="mt-2 space-y-1 text-xs">
						{#each data.history.entity_reviews as r (r.id)}<li>
								<VerificationBadge state={r.to_state} size="xs" />
								{r.rationale ?? ''}
							</li>{/each}
					</ul>
				{/if}
			</div>
		</div>
	</aside>
</div>
