<script lang="ts">
	import { goto } from '$app/navigation';
	import TopBar from '$lib/components/TopBar.svelte';
	import DiveCard from '$lib/components/DiveCard.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import ImportDialog from '$lib/components/ImportDialog.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { library } from '$lib/state/library.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import { fileUrl } from '$lib/api/library';
	import { onMount } from 'svelte';

	let importOpen = $state(false);
	let query = $state('');
	let creating = $state(false);

	onMount(() => {
		void library.loadAllMedia();
	});

	const filtered = $derived.by(() => {
		const q = query.trim().toLowerCase();
		if (!q) return library.dives;
		return library.dives.filter(
			(d) =>
				(d.site_name ?? '').toLowerCase().includes(q) ||
				String(d.dive_number ?? '').includes(q) ||
				(d.notes ?? '').toLowerCase().includes(q) ||
				d.buddies.some((b) => b.toLowerCase().includes(q))
		);
	});

	function thumbFor(diveId: string): string | null {
		const m = library.mediaForDive(diveId).find((m) => m.thumbnail_path);
		return m ? fileUrl(m.thumbnail_path) : null;
	}

	async function newDive() {
		creating = true;
		try {
			const d = await library.createDive({});
			await goto(`/dives/${d.id}`);
		} catch (e) {
			ui.error(e, 'Could not create dive');
		} finally {
			creating = false;
		}
	}
</script>

<TopBar crumbs={[{ label: 'Dives' }]}>
	{#snippet actions()}
		<button class="btn" onclick={() => (importOpen = true)}
			><Icon name="import" /> Import footage</button
		>
		<button class="btn btn-primary" onclick={newDive} disabled={creating}
			><Icon name="plus" /> New dive</button
		>
	{/snippet}
</TopBar>

<div class="page scroll">
	<div class="toolbar">
		<h1>Dive library</h1>
		<div class="search">
			<Icon name="search" size={14} />
			<input
				class="input"
				type="search"
				placeholder="Search site, number, buddy…"
				bind:value={query}
			/>
		</div>
	</div>

	{#if !library.divesLoaded}
		<div class="center"><span class="spinner"></span></div>
	{:else if library.dives.length === 0}
		<EmptyState
			icon="dive"
			title="Log your first dive"
			description="Create a dive, then import the GoPro or phone footage from it. Metadata, a playback proxy and later the AI analysis are produced on this computer."
		>
			<button class="btn btn-primary" onclick={newDive} disabled={creating}
				><Icon name="plus" /> New dive</button
			>
			<button class="btn" onclick={() => (importOpen = true)}
				><Icon name="import" /> Import footage</button
			>
		</EmptyState>
	{:else if filtered.length === 0}
		<EmptyState
			icon="search"
			title="No dives match"
			description="Try a different site name or dive number."
			compact
		/>
	{:else}
		<div class="grid">
			{#each filtered as d (d.id)}
				<DiveCard dive={d} thumbnail={thumbFor(d.id)} />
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
		gap: var(--space-4);
		margin-bottom: var(--space-5);
	}
	.search {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		width: 20rem;
		color: var(--text-muted);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
		gap: var(--space-4);
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
