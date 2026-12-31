<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import * as api from '$lib/api/reef';
	import { reef } from '$lib/state/reef.svelte';
	import { ui } from '$lib/state/ui.svelte';

	let creating = $state(false);
	let name = $state('');
	let description = $state('');
	let prefix = $state('COR');

	onMount(() => reef.start());

	async function create() {
		if (!name.trim()) return;
		try {
			const p = await api.createProject({
				name: name.trim(),
				description: description.trim() || null,
				entity_code_prefix: prefix.trim().toUpperCase() || 'COR'
			});
			reef.upsertProject(p);
			creating = false;
			name = '';
			description = '';
			await goto(`/projects/${p.id}`);
		} catch (e) {
			ui.error(e, 'Could not create project');
		}
	}
</script>

<TopBar crumbs={[{ label: 'Conservation projects' }]}>
	{#snippet actions()}
		<button class="btn btn-primary" onclick={() => (creating = !creating)}
			><Icon name="plus" /> New project</button
		>
	{/snippet}
</TopBar>

<div class="page scroll">
	<h1>Conservation projects</h1>
	<p class="muted">
		Organization → project → dive site → monitoring plot → survey → observation → persistent
		reef entity. Projects created here work offline and sync later.
	</p>

	{#if creating}
		<section class="panel">
			<div class="panel-body stack">
				<div class="row">
					<div class="field grow">
						<label for="p-name">Name</label>
						<input
							id="p-name"
							class="input"
							bind:value={name}
							placeholder="e.g. Crystal Bay coral restoration"
						/>
					</div>
					<div class="field">
						<label for="p-prefix">Entity code prefix</label>
						<input id="p-prefix" class="input" bind:value={prefix} maxlength="6" />
					</div>
				</div>
				<div class="field">
					<label for="p-desc">Description</label>
					<textarea id="p-desc" class="textarea" bind:value={description}></textarea>
				</div>
				<div class="row">
					<button class="btn btn-primary" onclick={create} disabled={!name.trim()}
						>Create</button
					>
					<button class="btn btn-ghost" onclick={() => (creating = false)}>Cancel</button>
				</div>
			</div>
		</section>
	{/if}

	{#if !reef.loaded}
		<div class="center"><span class="spinner"></span></div>
	{:else if reef.projects.length === 0}
		<EmptyState
			icon="project"
			title="No projects yet"
			description="Create a reef-monitoring project to define plots and track coral colonies across dives."
		>
			<button class="btn btn-primary" onclick={() => (creating = true)}
				><Icon name="plus" /> New project</button
			>
		</EmptyState>
	{:else}
		<div class="grid">
			{#each reef.projects as p (p.id)}
				<a class="card proj" href="/projects/{p.id}">
					<div class="row">
						<h3 class="grow truncate">{p.name}</h3>
						<span class="badge {p.status === 'ACTIVE' ? 'badge-teal' : ''}"
							>{p.status.toLowerCase()}</span
						>
					</div>
					{#if p.description}<p class="muted small clamp">{p.description}</p>{/if}
					<div class="facts small muted">
						<span>{reef.plotsFor(p.id).length} plots</span>
						<span>{reef.entitiesFor(p.id).length} entities</span>
						<span
							>{p.accepts_contributions
								? 'accepts contributions'
								: 'closed to contributions'}</span
						>
					</div>
				</a>
			{/each}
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
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(17.5rem, 1fr));
		gap: var(--space-4);
	}
	.proj {
		padding: var(--space-4);
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		color: inherit;
		text-decoration: none;
	}
	.small {
		font-size: var(--text-sm);
	}
	.clamp {
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.facts {
		display: flex;
		gap: var(--space-3);
		flex-wrap: wrap;
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
