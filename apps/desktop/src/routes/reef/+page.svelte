<script lang="ts">
	import { onMount } from 'svelte';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import ReefEntityCard from '$lib/components/ReefEntityCard.svelte';
	import { reef } from '$lib/state/reef.svelte';

	let projectFilter = $state('');
	let query = $state('');

	onMount(() => reef.start());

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
		grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
		gap: var(--space-3);
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
