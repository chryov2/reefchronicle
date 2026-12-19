<script lang="ts">
	import { onMount } from 'svelte';
	import { openUrl } from '@tauri-apps/plugin-opener';
	import type { DiveSite } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import * as api from '$lib/api/reef';
	import { reef, formatCoords, mapsUrl } from '$lib/state/reef.svelte';
	import { ui } from '$lib/state/ui.svelte';

	let creating = $state(false);
	let draft = $state({
		name: '',
		region: '',
		country_code: '',
		latitude: '',
		longitude: '',
		depth_min_m: '',
		depth_max_m: '',
		sensitive: false,
		description: ''
	});

	onMount(() => reef.start());
	const num = (v: string) => (v.trim() === '' ? null : Number(v));

	async function create() {
		if (!draft.name.trim()) return;
		try {
			const s = await api.createSite({
				name: draft.name.trim(),
				region: draft.region.trim() || null,
				country_code: draft.country_code.trim().toUpperCase() || null,
				latitude: num(draft.latitude),
				longitude: num(draft.longitude),
				location_precision_m: 100,
				depth_min_m: num(draft.depth_min_m),
				depth_max_m: num(draft.depth_max_m),
				sensitive: draft.sensitive,
				description: draft.description.trim() || null
			});
			reef.upsertSite(s);
			creating = false;
			draft = {
				name: '',
				region: '',
				country_code: '',
				latitude: '',
				longitude: '',
				depth_min_m: '',
				depth_max_m: '',
				sensitive: false,
				description: ''
			};
		} catch (e) {
			ui.error(e, 'Could not create site');
		}
	}

	async function toggleSensitive(s: DiveSite) {
		try {
			reef.upsertSite(await api.updateSite(s.id, { sensitive: !s.sensitive }));
		} catch (e) {
			ui.error(e, 'Could not update site');
		}
	}

	async function remove(s: DiveSite) {
		if (!confirm(`Delete site ${s.name}?`)) return;
		try {
			await api.deleteSite(s.id);
			await reef.refresh();
		} catch (e) {
			ui.error(e, 'Could not delete site');
		}
	}
</script>

<TopBar crumbs={[{ label: 'Reef sites' }]}>
	{#snippet actions()}
		<button class="btn btn-primary" onclick={() => (creating = !creating)}
			><Icon name="plus" /> New site</button
		>
	{/snippet}
</TopBar>

<div class="page scroll">
	<h1>Dive and reef sites</h1>
	<p class="muted">
		Coordinates are approximate surface positions, not underwater locations. Mark restoration or
		fragile sites as sensitive: their coordinates are never shared publicly.
	</p>

	{#if creating}
		<section class="panel">
			<div class="panel-body stack">
				<div class="grid4">
					<div class="field span2">
						<label for="s-name">Name</label><input
							id="s-name"
							class="input"
							bind:value={draft.name}
						/>
					</div>
					<div class="field">
						<label for="s-region">Region</label><input
							id="s-region"
							class="input"
							bind:value={draft.region}
						/>
					</div>
					<div class="field">
						<label for="s-cc">Country code</label><input
							id="s-cc"
							class="input"
							maxlength="2"
							bind:value={draft.country_code}
						/>
					</div>
					<div class="field">
						<label for="s-lat">Latitude</label><input
							id="s-lat"
							class="input"
							type="number"
							step="0.0001"
							bind:value={draft.latitude}
						/>
					</div>
					<div class="field">
						<label for="s-lon">Longitude</label><input
							id="s-lon"
							class="input"
							type="number"
							step="0.0001"
							bind:value={draft.longitude}
						/>
					</div>
					<div class="field">
						<label for="s-dmin">Depth min (m)</label><input
							id="s-dmin"
							class="input"
							type="number"
							bind:value={draft.depth_min_m}
						/>
					</div>
					<div class="field">
						<label for="s-dmax">Depth max (m)</label><input
							id="s-dmax"
							class="input"
							type="number"
							bind:value={draft.depth_max_m}
						/>
					</div>
					<div class="field span4">
						<label for="s-desc">Description</label><input
							id="s-desc"
							class="input"
							bind:value={draft.description}
						/>
					</div>
				</div>
				<label class="row small"
					><input type="checkbox" bind:checked={draft.sensitive} /> Sensitive location (restoration
					structures, protected or fragile reef)</label
				>
				<div class="row">
					<button class="btn btn-primary" onclick={create} disabled={!draft.name.trim()}
						>Create site</button
					>
					<button class="btn btn-ghost" onclick={() => (creating = false)}>Cancel</button>
				</div>
			</div>
		</section>
	{/if}

	{#if !reef.loaded}
		<div class="center"><span class="spinner"></span></div>
	{:else if reef.sites.length === 0}
		<EmptyState
			icon="site"
			title="No sites yet"
			description="Add the reef sites you dive or monitor. Plots inside projects reference these sites."
		>
			<button class="btn btn-primary" onclick={() => (creating = true)}
				><Icon name="plus" /> New site</button
			>
		</EmptyState>
	{:else}
		<section class="panel">
			<table class="table">
				<thead
					><tr
						><th>Name</th><th>Region</th><th>Surface position</th><th>Depth</th><th
							>Plots</th
						><th>Sensitive</th><th></th></tr
					></thead
				>
				<tbody>
					{#each reef.sites as s (s.id)}
						<tr>
							<td
								><strong>{s.name}</strong>{#if s.description}<div
										class="faint small"
									>
										{s.description}
									</div>{/if}</td
							>
							<td>{[s.region, s.country_code].filter(Boolean).join(', ') || '—'}</td>
							<td class="mono small">
								{formatCoords(s.latitude, s.longitude)}
								{#if s.latitude != null && s.longitude != null}
									<button
										class="btn btn-ghost btn-sm"
										onclick={() => openUrl(mapsUrl(s.latitude!, s.longitude!))}
										>Open in map <Icon name="reveal" size={10} /></button
									>
								{/if}
							</td>
							<td>{s.depth_min_m ?? '?'}–{s.depth_max_m ?? '?'} m</td>
							<td>{reef.plots.filter((p) => p.site_id === s.id).length}</td>
							<td
								><label class="row small"
									><input
										type="checkbox"
										checked={s.sensitive}
										onchange={() => toggleSensitive(s)}
									/>{s.sensitive ? 'protected' : 'no'}</label
								></td
							>
							<td
								><button
									class="btn btn-ghost btn-icon btn-danger"
									onclick={() => remove(s)}
									aria-label="Delete site"><Icon name="trash" size={14} /></button
								></td
							>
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
	.grid4 {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: var(--space-3);
	}
	.span2 {
		grid-column: span 2;
	}
	.span4 {
		grid-column: span 4;
	}
	.small {
		font-size: var(--text-sm);
	}
	.table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-sm);
	}
	.table th,
	.table td {
		text-align: left;
		padding: 0.5rem var(--space-4);
		border-top: 1px solid var(--border);
		vertical-align: top;
	}
	.table thead th {
		border-top: none;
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
