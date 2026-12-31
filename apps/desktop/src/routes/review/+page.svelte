<script lang="ts">
	import { onMount } from 'svelte';
	import type { Contribution, MatchProposal, Observation } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import MatchCandidates from '$lib/components/MatchCandidates.svelte';
	import * as api from '$lib/api/reef';
	import { fileUrl } from '$lib/api/library';
	import { reef } from '$lib/state/reef.svelte';
	import { ui } from '$lib/state/ui.svelte';

	let observations = $state<Observation[]>([]);
	let proposals = $state<Record<string, MatchProposal[]>>({});
	let contributions = $state<Contribution[]>([]);
	let loading = $state(true);
	let busy = $state(false);

	async function load() {
		loading = true;
		try {
			const [obs, contribs] = await Promise.all([
				api.listObservations(),
				api.listContributions()
			]);
			observations = obs;
			contributions = contribs;
			const entries = await Promise.all(
				obs.map(async (o) => [o.id, await api.matchProposals(o.id)] as const)
			);
			proposals = Object.fromEntries(entries);
		} catch (e) {
			ui.error(e, 'Could not load review queue');
		} finally {
			loading = false;
		}
	}
	onMount(() => {
		reef.start();
		void load();
	});

	async function decide(
		o: Observation,
		decision: 'confirm' | 'reject' | 'create_new',
		proposalId?: string
	) {
		busy = true;
		try {
			await api.decideMatch({ observation_id: o.id, decision, proposal_id: proposalId });
			await reef.refreshEntities();
			await load();
		} catch (e) {
			ui.error(e, 'Decision failed');
		} finally {
			busy = false;
		}
	}

	const pendingContribs = $derived(
		contributions.filter((c) => c.status === 'OFFERED' || c.status === 'ACCEPTED')
	);
</script>

<TopBar crumbs={[{ label: 'Coral matches' }]} />

<div class="page scroll">
	<h1>Coral matches</h1>
	<p class="muted">
		Unverified reef matches and contribution offers. Unverified matches stay browsable; nothing
		is merged until someone decides. To check what the AI found in your clips, open
		<a href="/sightings">Sightings</a>.
	</p>

	<section class="panel">
		<div class="panel-header">
			<h3>Observations awaiting a match decision</h3>
			<span class="badge badge-warning">{observations.length}</span>
		</div>
		{#if loading}
			<div class="panel-body"><span class="spinner"></span></div>
		{:else if observations.length === 0}
			<EmptyState
				icon="check"
				title="Nothing to review"
				description="All reef observations are linked to an entity or have no candidates."
				compact
			/>
		{:else}
			{#each observations as o (o.id)}
				<div class="item">
					<div class="left">
						{#if o.thumbnail_path}<img src={fileUrl(o.thumbnail_path)} alt="" />{/if}
						<div class="small">
							<strong>{o.taxon_name ?? 'Reef feature'}</strong>
							<div class="muted">
								{reef.project(o.project_id)?.name ?? '—'}{reef.plot(o.plot_id)
									? ` · ${reef.plot(o.plot_id)?.code}`
									: ''}
							</div>
							<div class="faint">
								{o.observed_at
									? new Date(o.observed_at).toLocaleString()
									: 'undated'}
							</div>
							{#if o.media_asset_id}<a
									href="/media/{o.media_asset_id}?t={o.time_s ?? 0}"
									>Open in workstation</a
								>{/if}
						</div>
					</div>
					<div class="right">
						<MatchCandidates
							proposals={(proposals[o.id] ?? []).filter(
								(p) => p.method === 'COMBINED'
							)}
							{busy}
							onconfirm={(pid) => decide(o, 'confirm', pid)}
							onreject={(pid) => decide(o, 'reject', pid)}
						/>
						<button
							class="btn btn-sm"
							onclick={() => decide(o, 'create_new')}
							disabled={busy}>Create new entity</button
						>
					</div>
				</div>
			{/each}
		{/if}
	</section>

	<section class="panel">
		<div class="panel-header">
			<h3>Contributions</h3>
			<span class="badge">{pendingContribs.length}</span>
		</div>
		{#if pendingContribs.length === 0}
			<p class="panel-body muted small">No open contribution offers.</p>
		{:else}
			<ul class="plain">
				{#each pendingContribs as c (c.id)}
					<li class="row small">
						<span
							class="badge {c.status === 'ACCEPTED'
								? 'badge-success'
								: 'badge-warning'}">{c.status.toLowerCase()}</span
						>
						<span class="grow">{c.project_name} · {c.reason ?? ''}</span>
						<a href="/dives/{c.dive_id}">Open dive</a>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
</div>

<style>
	.page {
		flex: 1;
		padding: var(--space-5) var(--space-6);
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
	.item {
		display: grid;
		grid-template-columns: 16.25rem 1fr;
		gap: var(--space-4);
		padding: var(--space-3) var(--space-4);
		border-top: 1px solid var(--border);
	}
	.left {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.left img {
		width: 100%;
		aspect-ratio: 16 / 9;
		object-fit: cover;
		border-radius: var(--radius-md);
	}
	.right {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.small {
		font-size: var(--text-sm);
	}
	.plain {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.plain li {
		padding: var(--space-2) var(--space-4);
		border-top: 1px solid var(--border);
	}
</style>
