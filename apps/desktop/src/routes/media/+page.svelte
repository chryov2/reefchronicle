<script lang="ts">
	import { onMount } from 'svelte';
	import TopBar from '$lib/components/TopBar.svelte';
	import MediaCard from '$lib/components/MediaCard.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import ImportDialog from '$lib/components/ImportDialog.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { library } from '$lib/state/library.svelte';
	import { verifyMediaFiles } from '$lib/api/library';
	import { ui } from '$lib/state/ui.svelte';

	let importOpen = $state(false);
	let filter = $state<'all' | 'unassigned' | 'missing' | 'duplicates'>('all');
	let loading = $state(true);
	let verifying = $state(false);

	onMount(() => {
		library.loadAllMedia().finally(() => (loading = false));
	});

	const all = $derived(library.allMedia());
	const shown = $derived(
		all.filter((m) =>
			filter === 'unassigned'
				? m.dive_id == null
				: filter === 'missing'
					? m.file_status === 'MISSING'
					: filter === 'duplicates'
						? m.import_status === 'DUPLICATE'
						: true
		)
	);
	const counts = $derived({
		unassigned: all.filter((m) => m.dive_id == null).length,
		missing: all.filter((m) => m.file_status === 'MISSING').length,
		duplicates: all.filter((m) => m.import_status === 'DUPLICATE').length
	});

	async function verify() {
		verifying = true;
		try {
			const result = await verifyMediaFiles();
			await library.loadAllMedia();
			const missing = result.filter((r) => r.file_status === 'MISSING').length;
			ui.toast(
				missing ? 'warning' : 'success',
				missing ? `${missing} file${missing === 1 ? '' : 's'} missing` : 'All files present'
			);
		} catch (e) {
			ui.error(e, 'Verification failed');
		} finally {
			verifying = false;
		}
	}
</script>

<TopBar crumbs={[{ label: 'All media' }]}>
	{#snippet actions()}
		<button class="btn" onclick={verify} disabled={verifying}>
			{#if verifying}<span class="spinner"></span>{:else}<Icon name="check" />{/if} Verify files
		</button>
		<button class="btn btn-primary" onclick={() => (importOpen = true)}
			><Icon name="import" /> Import</button
		>
	{/snippet}
</TopBar>

<div class="page scroll">
	<div class="toolbar">
		<h1>All media</h1>
		<div class="filters" role="tablist">
			<button class="chip" class:on={filter === 'all'} onclick={() => (filter = 'all')}
				>All {all.length}</button
			>
			<button
				class="chip"
				class:on={filter === 'unassigned'}
				onclick={() => (filter = 'unassigned')}>Unassigned {counts.unassigned}</button
			>
			<button
				class="chip"
				class:on={filter === 'duplicates'}
				onclick={() => (filter = 'duplicates')}>Duplicates {counts.duplicates}</button
			>
			<button
				class="chip"
				class:on={filter === 'missing'}
				onclick={() => (filter = 'missing')}>Missing {counts.missing}</button
			>
		</div>
	</div>
	{#if loading}
		<div class="center"><span class="spinner"></span></div>
	{:else if all.length === 0}
		<EmptyState
			icon="film"
			title="The library is empty"
			description="Import footage to get started. ReefChronicle never copies or modifies your original files."
		>
			<button class="btn btn-primary" onclick={() => (importOpen = true)}
				><Icon name="import" /> Import footage</button
			>
		</EmptyState>
	{:else if shown.length === 0}
		<EmptyState
			icon="check"
			title="Nothing here"
			description="No media matches this filter."
			compact
		/>
	{:else}
		<div class="grid">
			{#each shown as m (m.id)}
				<MediaCard asset={m} />
			{/each}
		</div>
	{/if}
</div>

<ImportDialog bind:open={importOpen} />

<style>
	.page {
		flex: 1;
		padding: var(--space-5) var(--space-6);
	}
	.toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: var(--space-5);
		gap: var(--space-4);
	}
	.filters {
		display: flex;
		gap: var(--space-1);
	}
	.chip {
		border: 1px solid var(--border);
		background: var(--bg-panel);
		border-radius: var(--radius-pill);
		padding: 0.25rem 0.7rem;
		font-size: var(--text-xs);
		cursor: pointer;
	}
	.chip.on {
		background: var(--accent-soft);
		color: var(--accent);
		border-color: transparent;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(13.75rem, 1fr));
		gap: var(--space-3);
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
