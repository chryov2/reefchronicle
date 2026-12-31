<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import type { ProjectImpact } from '@reefchronicle/shared-types';
	import { ENTITY_KIND_LABELS } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import ReefEntityCard from '$lib/components/ReefEntityCard.svelte';
	import * as api from '$lib/api/reef';
	import { reef } from '$lib/state/reef.svelte';
	import { ui } from '$lib/state/ui.svelte';

	const id = $derived(page.params.id ?? '');
	let impact = $state<ProjectImpact | null>(null);
	let plotSite = $state('');
	let plotName = $state('');
	let plotDepthMin = $state('');
	let plotDepthMax = $state('');
	let plotLandmarks = $state('');
	let addingPlot = $state(false);

	onMount(() => reef.start());
	$effect(() => {
		const current = id;
		api.projectImpact(current)
			.then((v) => (impact = v))
			.catch(() => (impact = null));
	});

	const project = $derived(reef.project(id));
	const plots = $derived(reef.plotsFor(id));
	const surveys = $derived(reef.surveysFor(id));
	const entities = $derived(reef.entitiesFor(id));

	const num = (v: string) => (v.trim() === '' ? null : Number(v));

	async function addPlot() {
		try {
			const p = await api.createPlot(id, {
				site_id: plotSite || null,
				name: plotName.trim() || null,
				depth_min_m: num(plotDepthMin),
				depth_max_m: num(plotDepthMax),
				landmarks: plotLandmarks
					.split(',')
					.map((s) => s.trim())
					.filter(Boolean)
			});
			reef.upsertPlot(p);
			await reef.refresh();
			addingPlot = false;
			plotName = '';
			plotLandmarks = '';
			ui.toast('success', `Plot ${p.code} created`);
		} catch (e) {
			ui.error(e, 'Could not create plot');
		}
	}

	async function toggle(key: 'accepts_contributions') {
		if (!project) return;
		try {
			reef.upsertProject(await api.updateProject(id, { [key]: !project[key] }));
		} catch (e) {
			ui.error(e, 'Could not update project');
		}
	}

	async function setStatus(status: string) {
		try {
			reef.upsertProject(await api.updateProject(id, { status: status as never }));
		} catch (e) {
			ui.error(e, 'Could not update project');
		}
	}

	async function remove() {
		if (!confirm('Delete this project? Observations remain on their dives.')) return;
		try {
			await api.deleteProject(id);
			await reef.refresh();
			await goto('/projects');
		} catch (e) {
			ui.error(e, 'Could not delete project');
		}
	}
</script>

<TopBar crumbs={[{ label: 'Projects', href: '/projects' }, { label: project?.name ?? 'Project' }]}>
	{#snippet actions()}
		<button
			class="btn btn-ghost btn-icon btn-danger"
			onclick={remove}
			aria-label="Delete project"><Icon name="trash" /></button
		>
	{/snippet}
</TopBar>

<div class="page scroll">
	{#if !reef.loaded}
		<div class="center"><span class="spinner"></span></div>
	{:else if !project}
		<EmptyState icon="warning" title="Project not found"
			><a class="btn" href="/projects">All projects</a></EmptyState
		>
	{:else}
		<header>
			<h1>{project.name}</h1>
			{#if project.description}<p class="muted">{project.description}</p>{/if}
			<div class="row small">
				<label class="row">
					Status
					<select
						class="select"
						value={project.status}
						onchange={(e) => setStatus(e.currentTarget.value)}
					>
						{#each ['PLANNING', 'ACTIVE', 'PAUSED', 'COMPLETED'] as s (s)}<option
								value={s}>{s.toLowerCase()}</option
							>{/each}
					</select>
				</label>
				<label class="row"
					><input
						type="checkbox"
						checked={project.accepts_contributions}
						onchange={() => toggle('accepts_contributions')}
					/> Accept citizen-science contributions</label
				>
				<span class="faint"
					>Next entity code: {project.entity_code_prefix}-{String(
						project.next_entity_number
					).padStart(4, '0')}</span
				>
			</div>
		</header>

		{#if impact}
			<section class="panel">
				<div class="panel-header">
					<h3>Impact</h3>
					<span class="muted small">Counted from records on this computer</span>
				</div>
				<div class="panel-body stats">
					<div><strong>{impact.plots}</strong><span>plots</span></div>
					<div><strong>{impact.surveys}</strong><span>surveys</span></div>
					<div><strong>{impact.entities}</strong><span>reef entities</span></div>
					<div><strong>{impact.observations}</strong><span>observations</span></div>
					<div>
						<strong>{impact.repeat_observations}</strong><span>repeat observations</span
						>
					</div>
					<div><strong>{impact.reviewed_observations}</strong><span>reviewed</span></div>
					<div>
						<strong>{impact.plots_documented}</strong><span>plots documented</span>
					</div>
					<div>
						<strong>{impact.contributed_dives}</strong><span>contributed dives</span>
					</div>
				</div>
			</section>
		{/if}

		<section class="panel">
			<div class="panel-header">
				<h3>Monitoring plots</h3>
				<button class="btn btn-sm" onclick={() => (addingPlot = !addingPlot)}
					><Icon name="plus" size={12} /> Add plot</button
				>
			</div>
			{#if addingPlot}
				<div class="panel-body stack">
					<div class="row">
						<div class="field grow">
							<label for="pl-site">Dive site</label>
							<select id="pl-site" class="select" bind:value={plotSite}>
								<option value="">None</option>
								{#each reef.sites as s (s.id)}<option value={s.id}>{s.name}</option
									>{/each}
							</select>
						</div>
						<div class="field grow">
							<label for="pl-name">Name</label>
							<input
								id="pl-name"
								class="input"
								bind:value={plotName}
								placeholder="optional"
							/>
						</div>
						<div class="field">
							<label for="pl-dmin">Depth min</label>
							<input
								id="pl-dmin"
								class="input"
								type="number"
								bind:value={plotDepthMin}
							/>
						</div>
						<div class="field">
							<label for="pl-dmax">Depth max</label>
							<input
								id="pl-dmax"
								class="input"
								type="number"
								bind:value={plotDepthMax}
							/>
						</div>
					</div>
					<div class="field">
						<label for="pl-lm">Landmarks (comma separated)</label>
						<input
							id="pl-lm"
							class="input"
							bind:value={plotLandmarks}
							placeholder="anchor block, frame 3, big rock"
						/>
					</div>
					<div class="row">
						<button class="btn btn-primary btn-sm" onclick={addPlot}
							>Create plot (code allocated automatically)</button
						>
						{#if reef.sites.length === 0}<a class="small" href="/sites"
								>Add a dive site first</a
							>{/if}
					</div>
				</div>
			{/if}
			{#if plots.length === 0}
				<EmptyState
					icon="site"
					title="No plots"
					description="Plots are the fixed areas divers revisit. Each plot gets a code like P01."
					compact
				/>
			{:else}
				<table class="table">
					<thead
						><tr
							><th>Code</th><th>Name</th><th>Site</th><th>Depth</th><th>Landmarks</th
							><th>Entities</th></tr
						></thead
					>
					<tbody>
						{#each plots as p (p.id)}
							<tr>
								<td class="mono"><strong>{p.code}</strong></td>
								<td>{p.name ?? '—'}</td>
								<td>{reef.site(p.site_id)?.name ?? '—'}</td>
								<td>{p.depth_min_m ?? '?'}–{p.depth_max_m ?? '?'} m</td>
								<td class="small">{p.landmarks.join(', ') || '—'}</td>
								<td>{entities.filter((e) => e.plot_id === p.id).length}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{/if}
		</section>

		<section class="panel">
			<div class="panel-header">
				<h3>Persistent reef entities</h3>
				<span class="muted small">{entities.length}</span>
			</div>
			<div class="panel-body">
				{#if entities.length === 0}
					<p class="muted small">
						Entities are created from observations in the workstation: assign a coral
						encounter to a plot, then confirm a match or create a new entity.
					</p>
				{:else}
					<div class="grid">
						{#each entities as e (e.id)}<ReefEntityCard entity={e} />{/each}
					</div>
				{/if}
			</div>
		</section>

		<section class="panel">
			<div class="panel-header">
				<h3>Surveys</h3>
				<span class="muted small">{surveys.length}</span>
			</div>
			{#if surveys.length === 0}
				<p class="panel-body muted small">
					Surveys are created from the observation panel when you assign footage to a
					plot.
				</p>
			{:else}
				<table class="table">
					<thead
						><tr
							><th>Date</th><th>Plot</th><th>Method</th><th>Status</th><th>Dive</th
							></tr
						></thead
					>
					<tbody>
						{#each surveys as s (s.id)}
							<tr>
								<td
									>{s.surveyed_at
										? new Date(s.surveyed_at).toLocaleDateString()
										: '—'}</td
								>
								<td class="mono">{reef.plot(s.plot_id)?.code ?? '—'}</td>
								<td>{s.method.toLowerCase().replace('_', ' ')}</td>
								<td>{s.status.toLowerCase()}</td>
								<td
									>{#if s.dive_id}<a href="/dives/{s.dive_id}">open</a
										>{:else}—{/if}</td
								>
							</tr>
						{/each}
					</tbody>
				</table>
			{/if}
		</section>
		<p class="faint small">Entity kinds: {Object.values(ENTITY_KIND_LABELS).join(', ')}.</p>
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
	header {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	header .row {
		flex-wrap: wrap;
		gap: var(--space-4);
	}
	header .select {
		width: auto;
	}
	.small {
		font-size: var(--text-sm);
	}
	.stats {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(7.5rem, 1fr));
		gap: var(--space-3);
	}
	.stats div {
		display: flex;
		flex-direction: column;
	}
	.stats strong {
		font-size: var(--text-xl);
	}
	.stats span {
		font-size: var(--text-xs);
		color: var(--text-muted);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12.5rem, 1fr));
		gap: var(--space-3);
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
