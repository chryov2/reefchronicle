<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import type { EntityHistory, Observation } from '@reefchronicle/shared-types';
	import {
		CONDITION_FIELDS,
		CONDITION_LABELS,
		ENTITY_KIND_LABELS,
		VERIFICATION_LABELS
	} from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import ReefObservationCard from '$lib/components/ReefObservationCard.svelte';
	import ReefComparison from '$lib/components/ReefComparison.svelte';
	import * as api from '$lib/api/reef';
	import { reef } from '$lib/state/reef.svelte';
	import { ui } from '$lib/state/ui.svelte';

	const id = $derived(page.params.id ?? '');
	let history = $state<EntityHistory | null>(null);
	let error = $state<string | null>(null);
	let leftId = $state<string | null>(null);
	let rightId = $state<string | null>(null);
	let editingObs = $state<Observation | null>(null);

	onMount(() => reef.start());

	async function load(entityId: string) {
		try {
			history = await api.reefEntityHistory(entityId);
			error = null;
			const obs = history.observations;
			if (obs.length >= 1) {
				leftId = leftId && obs.some((o) => o.id === leftId) ? leftId : obs[0]!.id;
				rightId =
					rightId && obs.some((o) => o.id === rightId)
						? rightId
						: obs[obs.length - 1]!.id;
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}
	$effect(() => {
		void reef.revision;
		void load(id);
	});

	const entity = $derived(history?.entity);
	const left = $derived(history?.observations.find((o) => o.id === leftId) ?? null);
	const right = $derived(history?.observations.find((o) => o.id === rightId) ?? null);
	const taxonomyHistory = $derived(
		(history?.observations ?? [])
			.filter((o) => o.taxon_name)
			.map((o) => ({
				date: o.observed_at ?? o.created_at,
				name: o.taxon_name!,
				state: o.verification_state
			}))
	);

	function linkFor(o: Observation) {
		return history?.links.find((l) => l.observation_id === o.id);
	}
	function reviewsFor(o: Observation) {
		return history?.reviews.filter((r) => r.subject_id === o.id) ?? [];
	}

	async function saveObservation() {
		if (!editingObs) return;
		try {
			await api.updateObservation(editingObs.id, {
				condition: editingObs.condition,
				coverage_note: editingObs.coverage_note,
				notes: editingObs.notes
			});
			editingObs = null;
			await load(id);
			ui.toast('success', 'Condition notes saved');
		} catch (e) {
			ui.error(e, 'Could not save');
		}
	}

	async function rename(e: Event) {
		const v = (e.currentTarget as HTMLInputElement).value.trim();
		if (!entity || v === (entity.name ?? '')) return;
		try {
			reef.upsertEntity(await api.updateReefEntity(entity.id, { name: v || null }));
			await load(id);
		} catch (err) {
			ui.error(err, 'Could not rename');
		}
	}
</script>

<TopBar crumbs={[{ label: 'Reef entities', href: '/reef' }, { label: entity?.code ?? 'Entity' }]} />

<div class="page scroll">
	{#if error}
		<EmptyState icon="warning" title="Entity not found" description={error}
			><a class="btn" href="/reef">All entities</a></EmptyState
		>
	{:else if !history || !entity}
		<div class="center"><span class="spinner"></span></div>
	{:else}
		<header>
			<div class="row">
				<h1 class="mono">{entity.code}</h1>
				<span class="badge badge-teal">{ENTITY_KIND_LABELS[entity.kind]}</span>
				<span class="badge">{entity.status.toLowerCase()}</span>
			</div>
			<input
				class="input name"
				value={entity.name ?? ''}
				placeholder="Add a name…"
				onchange={rename}
			/>
			<p class="muted small">
				{reef.project(entity.project_id)?.name ?? 'Project'}{reef.plot(entity.plot_id)
					? ` · Plot ${reef.plot(entity.plot_id)?.code}`
					: ''}
				{#if entity.taxon_name}· {entity.taxon_name}{/if}
				{#if entity.depth_m != null}· ~{entity.depth_m.toFixed(1)} m{/if}
				· {history.observations.length} observation{history.observations.length === 1
					? ''
					: 's'}
				{#if entity.first_observed_at}· first {new Date(
						entity.first_observed_at
					).toLocaleDateString()}{/if}
				{#if entity.last_observed_at}· last {new Date(
						entity.last_observed_at
					).toLocaleDateString()}{/if}
			</p>
			<p class="faint tiny mono selectable">UUID {entity.id}</p>
		</header>

		{#if history.observations.length === 0}
			<EmptyState
				icon="site"
				title="No observations linked"
				description="Confirm a match from the workstation to add observations to this entity."
				compact
			/>
		{:else}
			<section class="panel">
				<div class="panel-header">
					<h3>Timeline</h3>
					<span class="muted small"
						>Chronological observations. Absence from a video is coverage, not
						condition.</span
					>
				</div>
				<div class="timeline">
					{#each history.observations as o (o.id)}
						<ReefObservationCard
							observation={o}
							link={linkFor(o)}
							selectedLeft={o.id === leftId}
							selectedRight={o.id === rightId}
							onleft={() => (leftId = o.id)}
							onright={() => (rightId = o.id)}
							onedit={() =>
								(editingObs = structuredClone($state.snapshot(o)) as Observation)}
						/>
					{/each}
				</div>
			</section>

			<section class="panel">
				<div class="panel-header">
					<h3>Side-by-side comparison</h3>
					<span class="muted small">Pick ‘A’ and ‘B’ on the timeline</span>
				</div>
				<div class="panel-body">
					<ReefComparison {left} {right} />
				</div>
			</section>
		{/if}

		{#if editingObs}
			<section class="panel">
				<div class="panel-header">
					<h3>
						Condition notes · {editingObs.observed_at
							? new Date(editingObs.observed_at).toLocaleDateString()
							: 'undated'}
					</h3>
				</div>
				<div class="panel-body stack">
					{#each CONDITION_FIELDS as f (f)}
						<div class="row">
							<label class="row cond"
								><input
									type="checkbox"
									checked={editingObs.condition[f]?.flag ?? false}
									onchange={(e) => {
										editingObs!.condition = {
											...editingObs!.condition,
											[f]: {
												...(editingObs!.condition[f] ?? {}),
												flag: e.currentTarget.checked
											}
										};
									}}
								/>
								{CONDITION_LABELS[f]}</label
							>
							<input
								class="input grow"
								placeholder="note"
								value={editingObs.condition[f]?.note ?? ''}
								oninput={(e) => {
									editingObs!.condition = {
										...editingObs!.condition,
										[f]: {
											flag: editingObs!.condition[f]?.flag ?? false,
											note: e.currentTarget.value
										}
									};
								}}
							/>
						</div>
					{/each}
					<div class="field">
						<label for="cov">Coverage note</label><input
							id="cov"
							class="input"
							bind:value={editingObs.coverage_note}
						/>
					</div>
					<div class="field">
						<label for="nts">Notes</label><textarea
							id="nts"
							class="textarea"
							bind:value={editingObs.notes}></textarea>
					</div>
					<p class="faint tiny">
						Record what is visible. Growth cannot be measured from uncalibrated imagery;
						describe it as “apparent”.
					</p>
					<div class="row">
						<button class="btn btn-primary btn-sm" onclick={saveObservation}
							>Save</button
						>
						<button class="btn btn-ghost btn-sm" onclick={() => (editingObs = null)}
							>Cancel</button
						>
					</div>
				</div>
			</section>
		{/if}

		<div class="two">
			<section class="panel">
				<div class="panel-header"><h3>Taxonomy history</h3></div>
				<div class="panel-body">
					{#if taxonomyHistory.length === 0}
						<p class="muted small">No identifications recorded.</p>
					{:else}
						<ul class="plain small">
							{#each taxonomyHistory as t, i (i)}
								<li>
									<span class="mono faint"
										>{new Date(t.date).toLocaleDateString()}</span
									>
									{t.name}
									<span class="faint">· {VERIFICATION_LABELS[t.state]}</span>
								</li>
							{/each}
						</ul>
					{/if}
				</div>
			</section>
			<section class="panel">
				<div class="panel-header"><h3>Reviews and history</h3></div>
				<div class="panel-body">
					<ul class="plain small">
						{#each history.observations as o (o.id)}
							{#each reviewsFor(o) as r (r.id)}
								<li>
									<span class="mono faint"
										>{new Date(r.created_at).toLocaleDateString()}</span
									>
									{r.reviewer_role ? r.reviewer_role.toLowerCase() : 'diver'}:
									{VERIFICATION_LABELS[
										r.to_state as keyof typeof VERIFICATION_LABELS
									] ?? r.to_state}
									{#if r.rationale}<span class="faint">“{r.rationale}”</span>{/if}
								</li>
							{/each}
						{/each}
						{#each history.events as ev (ev.id)}
							<li>
								<span class="mono faint"
									>{new Date(ev.created_at).toLocaleDateString()}</span
								>
								{ev.event_type.toLowerCase().replaceAll('_', ' ')}
							</li>
						{/each}
						{#if history.reviews.length === 0 && history.events.length === 0}<li
								class="faint"
							>
								Nothing yet
							</li>{/if}
					</ul>
				</div>
			</section>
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
	header {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.name {
		max-width: 28rem;
		font-size: var(--text-lg);
	}
	.small {
		font-size: var(--text-sm);
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.timeline {
		display: flex;
		gap: var(--space-3);
		overflow-x: auto;
		padding: var(--space-3) var(--space-4);
	}
	.cond {
		width: 12rem;
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--space-4);
	}
	.plain {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
