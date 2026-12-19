<script lang="ts">
	import { enhance } from '$app/forms';
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import Stat from '$lib/components/Stat.svelte';
	import VerificationBadge from '$lib/components/VerificationBadge.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import { formatDate } from '$lib/format';
	let { data, form }: PageProps = $props();
</script>

<svelte:head><title>Species passport · ReefChronicle</title></svelte:head>
<PageHeader
	title="Marine Life Passport"
	eyebrow="Your collection"
	description="Every species and genus you have encountered, with how sure we are. AI-only sightings stay marked until you or a reviewer confirm them."
/>

<div class="mb-6 grid grid-cols-3 gap-3">
	<Stat label="Taxa" value={data.passport.taxa} />
	<Stat label="Encounters" value={data.passport.encounters} />
	<Stat label="Dives" value={data.passport.dives} />
</div>

<div class="grid gap-6 lg:grid-cols-3">
	<section class="lg:col-span-2">
		{#if data.passport.items.length === 0}
			<EmptyState
				title="No sightings in your passport yet"
				description="Add encounters to your passport from the desktop app after analysing a dive, then sync."
			/>
		{:else}
			<ul class="grid gap-3 sm:grid-cols-2">
				{#each data.passport.items as item (item.display_name)}
					<li class="card border border-base-300 bg-base-100">
						<div class="card-body p-4">
							<div class="flex items-start justify-between gap-2">
								<div>
									<h2 class="font-semibold italic">{item.display_name}</h2>
									<p class="text-xs opacity-60">{item.display_rank}</p>
								</div>
								<VerificationBadge state={item.best_verification} size="xs" />
							</div>
							<dl class="mt-2 grid grid-cols-2 gap-x-3 gap-y-1 text-xs">
								<dt class="opacity-60">Encounters</dt>
								<dd>{item.encounters} ({item.reviewed_encounters} reviewed)</dd>
								<dt class="opacity-60">Dives</dt>
								<dd>{item.dives}</dd>
								<dt class="opacity-60">First seen</dt>
								<dd>{formatDate(item.first_seen_at)}</dd>
								<dt class="opacity-60">Last seen</dt>
								<dd>{formatDate(item.last_seen_at)}</dd>
								<dt class="opacity-60">Where</dt>
								<dd>{item.site_names?.join(', ') || 'Unknown'}</dd>
							</dl>
							<div class="card-actions mt-2 justify-end">
								{#if item.taxon_id}<a
										class="btn btn-ghost btn-xs"
										href="/species/{item.taxon_id}">Species</a
									>{/if}
								{#if item.latest_encounter_id}<a
										class="btn btn-primary btn-xs"
										href="/encounters/{item.latest_encounter_id}"
										>Latest encounter</a
									>{/if}
							</div>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
	<aside>
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold">Bucket list</h2>
				<p class="text-xs opacity-60">
					Species you hope to see. Achieved items link to the encounter that ticked them
					off.
				</p>
				{#if form?.error}<div class="alert alert-error mt-2 text-xs" role="alert">
						{form.error}
					</div>{/if}
				<form method="POST" action="?/addBucket" use:enhance class="mt-2 flex gap-2">
					<input
						class="input input-bordered input-sm flex-1"
						name="label"
						placeholder="e.g. Manta alfredi"
						required
					/>
					<button class="btn btn-sm btn-primary">Add</button>
				</form>
				{#if data.bucket.length === 0}
					<p class="mt-3 text-xs opacity-60">Nothing on the list yet.</p>
				{:else}
					<ul class="mt-3 space-y-1 text-sm">
						{#each data.bucket as b (b.id)}
							<li class="flex items-center justify-between gap-2">
								<span class={b.achieved_at ? 'line-through opacity-60' : ''}
									>{b.label}</span
								>
								<span class="flex items-center gap-1">
									{#if b.achieved_at}<span class="badge badge-success badge-xs"
											>seen</span
										>{/if}
									<form method="POST" action="?/removeBucket" use:enhance>
										<input type="hidden" name="id" value={b.id} />
										<button
											class="btn btn-ghost btn-xs"
											aria-label="Remove {b.label}">✕</button
										>
									</form>
								</span>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
	</aside>
</div>
