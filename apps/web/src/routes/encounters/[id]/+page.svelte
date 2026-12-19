<script lang="ts">
	import { enhance } from '$app/forms';
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import VerificationBadge from '$lib/components/VerificationBadge.svelte';
	import TaxonFacts from '$lib/components/TaxonFacts.svelte';
	import {
		formatDateTime,
		formatPercent,
		formatTimecode,
		rankSummary,
		titleCase
	} from '$lib/format';
	let { data, form }: PageProps = $props();
	const e = $derived(data.encounter);
	const current = $derived(data.identifications[0] ?? null);
	const ranks = $derived(rankSummary(current?.ranks as never));
	const canReview = $derived(
		!!data.user &&
			(data.isOwner ||
				data.user.memberships.some((m) =>
					['REVIEWER', 'RESEARCHER', 'ORG_ADMIN'].includes(m.role)
				))
	);
</script>

<svelte:head
	><title>{current?.display_name ?? titleCase(e.category)} · Encounter · ReefChronicle</title
	></svelte:head
>

<PageHeader
	title={current?.display_name ?? titleCase(e.category)}
	eyebrow="{titleCase(e.kind)} · {titleCase(e.category)}"
	description="{formatTimecode(e.start_s)}–{formatTimecode(e.end_s)} in {data.dive
		? `dive #${data.dive.dive_number ?? '—'} at ${data.dive.site_name ?? 'unnamed site'}`
		: 'a dive'}"
>
	{#snippet actions()}
		<VerificationBadge state={current?.verification_state ?? e.verification_state} size="md" />
		{#if data.dive}<a class="btn btn-sm" href="/dives/{data.dive.id}">Open dive</a>{/if}
	{/snippet}
</PageHeader>

<div class="grid gap-6 lg:grid-cols-3">
	<section class="space-y-6 lg:col-span-2">
		<div class="overflow-hidden rounded-box border border-base-300 bg-neutral">
			{#if data.thumbnail_url}
				<img
					src={data.thumbnail_url}
					alt="Representative frame"
					class="mx-auto max-h-96 object-contain"
				/>
			{:else}
				<div class="p-10 text-center text-sm text-neutral-content/70">
					No frame shared for this encounter. The video stays on the diver's computer.
				</div>
			{/if}
		</div>

		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">
					Identification
				</h2>
				{#if !current}
					<p class="mt-2 text-sm opacity-70">No identification has been proposed yet.</p>
				{:else}
					<p class="mt-1 text-xs opacity-60">
						Proposed by {current.source === 'AI'
							? 'a local model (uncalibrated similarity scores, not probabilities)'
							: current.source === 'USER'
								? 'the diver'
								: 'a reviewer'} · {formatDateTime(current.created_at)}
					</p>
					<ol class="mt-3 space-y-1">
						{#each ranks as r (r.rank)}
							<li class="flex items-center gap-3 text-sm">
								<span class="w-16 text-xs uppercase opacity-60">{r.rank}</span>
								<span
									class="flex-1 {r.rank === 'species' || r.rank === 'genus'
										? 'italic'
										: ''}">{r.name}</span
								>
								{#if r.confidence != null}
									<progress
										class="progress w-24 {r.confidence >= 0.7
											? 'progress-success'
											: r.confidence >= 0.4
												? 'progress-warning'
												: 'progress-error'}"
										value={r.confidence}
										max="1"
										aria-label="Confidence {r.rank}"
									></progress>
									<span class="w-10 text-right text-xs tabular-nums opacity-70"
										>{formatPercent(r.confidence)}</span
									>
								{/if}
							</li>
						{/each}
					</ol>
					{#if current.display_rank && current.display_rank !== 'species'}
						<p class="mt-2 text-xs opacity-70">
							Shown as <em>{current.display_name}</em>: only the {current.display_rank}
							level is confident enough to display.
						</p>
					{/if}
					{#if Array.isArray(current.alternatives) && current.alternatives.length}
						<p class="mt-2 text-xs opacity-70">
							Alternatives: {(current.alternatives as { name?: string }[])
								.map((a) => a.name)
								.filter(Boolean)
								.join(', ')}
						</p>
					{/if}
				{/if}
				{#if data.identifications.length > 1}
					<details class="mt-3">
						<summary class="cursor-pointer text-xs opacity-70"
							>History ({data.identifications.length} identifications, append-only)</summary
						>
						<ul class="mt-2 space-y-1 text-xs">
							{#each data.identifications.slice(1) as h (h.id)}
								<li>
									{formatDateTime(h.created_at)} · {h.display_name} · {h.source} · <VerificationBadge
										state={h.verification_state}
										size="xs"
									/>
								</li>
							{/each}
						</ul>
					</details>
				{/if}
			</div>
		</div>

		{#if data.taxon}
			<div class="card border border-base-300 bg-base-100">
				<div class="card-body p-4">
					<div class="flex items-baseline justify-between">
						<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">
							About <em>{data.taxon.taxon.scientific_name}</em>
						</h2>
						<a class="link link-primary text-xs" href="/species/{data.taxon.taxon.id}"
							>Species page</a
						>
					</div>
					<TaxonFacts facts={data.taxon.facts} attribution={data.taxon.attribution} />
				</div>
			</div>
		{/if}
	</section>

	<aside class="space-y-6">
		{#if data.user}
			<div class="card border border-base-300 bg-base-100">
				<div class="card-body p-4">
					<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">
						Actions
					</h2>
					{#if form?.error}<div class="alert alert-error mt-2 text-xs" role="alert">
							{form.error}
						</div>{/if}
					{#if form?.ok}<div class="alert alert-success mt-2 text-xs" role="status">
							Saved.
						</div>{/if}
					{#if data.isOwner}
						<form method="POST" action="?/passport" use:enhance class="mt-2">
							<input type="hidden" name="add" value={data.inPassport ? '0' : '1'} />
							<button class="btn btn-sm w-full {data.inPassport ? '' : 'btn-primary'}"
								>{data.inPassport
									? 'Remove from passport'
									: 'Add to Marine Life Passport'}</button
							>
						</form>
					{/if}
					{#if canReview}
						<form method="POST" action="?/review" use:enhance class="mt-3 space-y-2">
							<p class="text-xs opacity-70">
								Record a review. Reviews are appended; nothing is overwritten.
							</p>
							<select
								class="select select-bordered select-sm w-full"
								name="to_state"
								required
							>
								<option value="USER_CONFIRMED">Confirm (diver)</option>
								<option value="EXPERT_VERIFIED">Verify (reviewer)</option>
								<option value="REJECTED">Reject</option>
							</select>
							<textarea
								class="textarea textarea-bordered textarea-sm w-full"
								name="rationale"
								placeholder="Rationale (optional)"></textarea>
							<button class="btn btn-sm btn-secondary w-full">Submit review</button>
						</form>
					{/if}
				</div>
			</div>
		{/if}
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Reviews</h2>
				{#if data.reviews.length === 0}
					<p class="mt-2 text-xs opacity-70">Not reviewed yet.</p>
				{:else}
					<ul class="mt-2 space-y-2 text-xs">
						{#each data.reviews as r (r.id)}
							<li>
								<div class="flex items-center gap-2">
									<VerificationBadge state={r.to_state} size="xs" /><span
										class="opacity-60"
										>{formatDateTime(r.created_at)}{r.reviewer_role
											? ` · ${titleCase(r.reviewer_role)}`
											: ''}</span
									>
								</div>
								{#if r.rationale}<p class="mt-0.5">{r.rationale}</p>{/if}
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Provenance</h2>
				{#if data.events.length === 0}
					<p class="mt-2 text-xs opacity-70">No provenance events synchronized.</p>
				{:else}
					<ul class="mt-2 space-y-1 text-xs">
						{#each data.events as ev (ev.id)}
							<li>
								<span class="opacity-60">{formatDateTime(ev.created_at)}</span> · {titleCase(
									ev.event_type
								)} by {ev.actor_type.toLowerCase()}{ev.model_family
									? ` (${ev.model_family}${ev.model_version ? ` ${ev.model_version}` : ''})`
									: ''}{ev.confidence != null
									? ` · ${formatPercent(ev.confidence)}`
									: ''}
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
	</aside>
</div>
