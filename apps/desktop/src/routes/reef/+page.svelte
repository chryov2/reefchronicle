<script lang="ts">
	import { onMount } from 'svelte';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import ReefEntityCard from '$lib/components/ReefEntityCard.svelte';
	import { reef } from '$lib/state/reef.svelte';
	import { syncSharedReefEntities, type SharedReefEntity } from '$lib/api/sync';

	let projectFilter = $state('');
	let query = $state('');

	let shared = $state<SharedReefEntity[]>([]);

	onMount(() => {
		reef.start();
		syncSharedReefEntities()
			.then((rows) => (shared = rows))
			.catch(() => (shared = []));
	});

	const shown = $derived(
		reef.entities.filter((e) => {
			if (projectFilter && e.project_id !== projectFilter) return false;
			const q = query.trim().toLowerCase();
			if (!q) return true;
			return [e.code, e.name, e.taxon_name, reef.plot(e.plot_id)?.code]
				.filter(Boolean)
				.some((s) => s!.toLowerCase().includes(q));
		})
	);
</script>

<TopBar crumbs={[{ label: 'Reef entities' }]} />

<div class="page scroll">
	<div class="toolbar">
		<div>
			<h1>Persistent reef entities</h1>
			<p class="muted">
				Coral colonies, patches, restoration colonies and landmarks followed across dives.
			</p>
		</div>
		<div class="row">
			<select class="select" bind:value={projectFilter}>
				<option value="">All projects</option>
				{#each reef.projects as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
			</select>
			<input
				class="input"
				type="search"
				placeholder="Code, name, taxon, plot…"
				bind:value={query}
			/>
		</div>
	</div>

	{#if !reef.loaded}
		<div class="center"><span class="spinner"></span></div>
	{:else if reef.entities.length === 0}
		<EmptyState
			icon="site"
			title="No reef entities yet"
			description="Open a clip in the workstation, select a coral encounter and use ‘Reef observation’ to assign it to a plot. Confirm a match or create a new entity (codes like COR-0001)."
		>
			<a class="btn" href="/projects">Projects</a>
		</EmptyState>
	{:else if shown.length === 0}
		<EmptyState icon="search" title="Nothing matches" compact />
	{:else}
		<div class="grid">
			{#each shown as e (e.id)}<ReefEntityCard entity={e} />{/each}
		</div>
	{/if}

	{#if shared.length > 0}
		<section class="shared" aria-labelledby="shared-heading">
			<h2 id="shared-heading">Shared in your projects</h2>
			<p class="muted">
				Entities other members recorded, received at the last sync. Read-only here; open
				them on the web to review.
			</p>
			<table class="table">
				<thead>
					<tr>
						<th scope="col">Code</th>
						<th scope="col">Kind</th>
						<th scope="col">Status</th>
						<th scope="col">Observations</th>
						<th scope="col">Last observed</th>
					</tr>
				</thead>
				<tbody>
					{#each shared as e (e.id)}
						<tr>
							<td class="mono"
								>{e.code ?? e.id.slice(0, 8)}{e.label ? ` · ${e.label}` : ''}</td
							>
							<td>{e.kind ?? 'Unknown'}</td>
							<td>{e.status ?? 'Unknown'}</td>
							<td>{e.observation_count}</td>
							<td>{e.last_observed_at ? e.last_observed_at.slice(0, 10) : '—'}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</section>
	{/if}
</div>

<style>
	.page {
		flex: 1;
		padding: var(--space-5) var(--space-6);
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
	.toolbar {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
		gap: var(--space-4);
		flex-wrap: wrap;
	}
	.toolbar .select,
	.toolbar .input {
		width: 14rem;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(13.75rem, 1fr));
		gap: var(--space-3);
	}
	.shared h2 {
		font-size: var(--text-lg);
		margin: 0;
	}
	.shared {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-sm);
	}
	.table th,
	.table td {
		text-align: left;
		padding: 0.45rem var(--space-4);
		border-top: 1px solid var(--border);
	}
	.table th {
		color: var(--text-muted);
		font-weight: 500;
		font-size: var(--text-xs);
		text-transform: uppercase;
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
