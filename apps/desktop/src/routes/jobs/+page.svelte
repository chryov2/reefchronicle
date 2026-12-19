<script lang="ts">
	import TopBar from '$lib/components/TopBar.svelte';
	import JobRow from '$lib/components/JobRow.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { jobs } from '$lib/state/jobs.svelte';
	import { library } from '$lib/state/library.svelte';
	import { onMount } from 'svelte';

	onMount(() => {
		void library.loadAllMedia();
	});

	const finished = $derived(
		jobs.jobs.filter((j) => j.status !== 'QUEUED' && j.status !== 'RUNNING')
	);
</script>

<TopBar crumbs={[{ label: 'Processing' }]}>
	{#snippet actions()}
		<button class="btn" onclick={() => jobs.clearFinished()} disabled={finished.length === 0}>
			<Icon name="trash" /> Clear finished
		</button>
	{/snippet}
</TopBar>

<div class="page scroll">
	<h1>Processing queue</h1>
	<p class="muted">
		Fingerprinting, proxies and AI analysis run on this computer. Jobs survive restarts and
		resume automatically.
	</p>

	<section class="panel">
		<div class="panel-header">
			<h3>Active</h3>
			<span class="badge badge-accent">{jobs.active.length}</span>
		</div>
		{#if !jobs.loaded}
			<div class="panel-body"><span class="spinner"></span></div>
		{:else if jobs.active.length === 0}
			<EmptyState
				icon="check"
				title="Nothing running"
				description="Import footage or start an analysis to see progress here."
				compact
			/>
		{:else}
			{#each jobs.active as job (job.id)}<JobRow {job} />{/each}
		{/if}
	</section>

	<section class="panel">
		<div class="panel-header">
			<h3>History</h3>
			<span class="badge">{finished.length}</span>
		</div>
		{#if finished.length === 0}
			<EmptyState icon="jobs" title="No finished jobs" compact />
		{:else}
			{#each finished as job (job.id)}<JobRow {job} />{/each}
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
	h1 + p {
		margin-top: calc(-1 * var(--space-2));
	}
</style>
