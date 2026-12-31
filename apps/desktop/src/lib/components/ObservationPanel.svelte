<script lang="ts">
	import { onMount } from 'svelte';
	import type {
		Encounter,
		MatchMethod,
		MatchProposal,
		Observation
	} from '@reefchronicle/shared-types';
	import {
		CONDITION_FIELDS,
		CONDITION_LABELS,
		MATCH_METHOD_LABELS,
		type ConditionNotes
	} from '@reefchronicle/shared-types';
	import * as api from '$lib/api/reef';
	import { fileUrl, reclassifyEncounter } from '$lib/api/library';
	import { encounters } from '$lib/state/encounters.svelte';
	import { reef } from '$lib/state/reef.svelte';
	import { jobs } from '$lib/state/jobs.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';
	import MatchCandidates from './MatchCandidates.svelte';

	let { encounter }: { encounter: Encounter } = $props();

	let observation = $state<Observation | null>(null);
	let proposals = $state<MatchProposal[]>([]);
	let projectId = $state('');
	let plotId = $state('');
	let surveyId = $state('');
	let depth = $state('');
	let coverage = $state('');
	let notes = $state('');
	let landmarks = $state('');
	let condition = $state<ConditionNotes>({});
	let method = $state<MatchMethod>('COMBINED');
	let busy = $state(false);
	let open = $state(false);
	let newSurveyNotes = $state('');
	let creatingSurvey = $state(false);

	onMount(() => reef.start());

	const matching = $derived(
		!!observation && jobs.activeForSubject('OBSERVATION', observation.id) !== undefined
	);
	const isReef = $derived(encounter.kind === 'REEF_FEATURE');
	let reclassifying = $state(false);

	async function markReef() {
		reclassifying = true;
		try {
			encounters.upsert(
				await reclassifyEncounter(
					encounter.id,
					'REEF_FEATURE',
					'marked as reef feature by the diver'
				)
			);
		} catch (e) {
			ui.error(e, 'Could not reclassify');
		} finally {
			reclassifying = false;
		}
	}

	async function load() {
		try {
			observation = await api.observationForEncounter(encounter.id);
			if (observation) {
				projectId = observation.project_id ?? '';
				plotId = observation.plot_id ?? '';
				surveyId = observation.survey_id ?? '';
				depth = observation.depth_m != null ? String(observation.depth_m) : '';
				coverage = observation.coverage_note ?? '';
				notes = observation.notes ?? '';
				landmarks = observation.landmarks.join(', ');
				condition = observation.condition ?? {};
				open = true;
				proposals = await api.matchProposals(observation.id);
			} else {
				proposals = [];
			}
		} catch (e) {
			ui.error(e, 'Could not load observation');
		}
	}
	$effect(() => {
		void encounter.id;
		void load();
	});
	$effect(() => {
		// Refetch proposals when a matching job reports back.
		void reef.revision;
		if (observation && !matching)
			void api.matchProposals(observation.id).then((p) => (proposals = p));
	});

	function toggleCondition(f: (typeof CONDITION_FIELDS)[number]) {
		const cur = condition[f] ?? { flag: false, note: '' };
		condition = { ...condition, [f]: { ...cur, flag: !cur.flag } };
	}
	const bleaching = $derived(encounter.condition_suggestion?.flags.possible_bleaching ?? null);
	function applyBleachingSuggestion() {
		if (!bleaching) return;
		const family =
			encounter.condition_suggestion?.provenance?.condition_assessor?.family ?? 'AI';
		const note = `AI suggestion applied (${family}, score ${bleaching.score.toFixed(2)}); checked by eye`;
		condition = { ...condition, possible_bleaching: { flag: true, note } };
	}
	function noteCondition(f: (typeof CONDITION_FIELDS)[number], note: string) {
		const cur = condition[f] ?? { flag: false };
		condition = { ...condition, [f]: { ...cur, note } };
	}

	async function save() {
		if (!projectId) {
			ui.toast('warning', 'Choose a project first');
			return;
		}
		busy = true;
		try {
			observation = await api.observeEncounter({
				encounter_id: encounter.id,
				project_id: projectId,
				plot_id: plotId || null,
				survey_id: surveyId || null,
				depth_m: depth.trim() === '' ? null : Number(depth),
				condition,
				coverage_note: coverage.trim() || null,
				notes: notes.trim() || null,
				landmarks: landmarks
					.split(',')
					.map((s) => s.trim())
					.filter(Boolean)
			});
			ui.toast(
				'success',
				'Observation saved',
				observation.depth_source === 'TELEMETRY'
					? 'Depth taken from aligned telemetry.'
					: undefined
			);
			proposals = await api.matchProposals(observation.id);
		} catch (e) {
			ui.error(e, 'Could not save observation');
		} finally {
			busy = false;
		}
	}

	async function createSurvey() {
		if (!projectId) return;
		creatingSurvey = true;
		try {
			const s = await api.createSurvey({
				project_id: projectId,
				plot_id: plotId || null,
				dive_id: encounter.dive_id,
				surveyed_at: new Date().toISOString(),
				notes: newSurveyNotes.trim() || null
			});
			reef.upsertSurvey(s);
			surveyId = s.id;
			newSurveyNotes = '';
		} catch (e) {
			ui.error(e, 'Could not create survey');
		} finally {
			creatingSurvey = false;
		}
	}

	async function findMatches() {
		if (!observation) return;
		busy = true;
		try {
			await api.findMatches(observation.id);
			ui.toast(
				'info',
				'Finding matches',
				'Comparing against previously recorded reef entities (appearance, location, combined).'
			);
		} catch (e) {
			ui.error(e, 'Could not start matching');
		} finally {
			busy = false;
		}
	}

	async function decide(
		decision: 'confirm' | 'reject' | 'create_new' | 'leave_unverified',
		proposalId?: string
	) {
		if (!observation) return;
		busy = true;
		try {
			observation = await api.decideMatch({
				observation_id: observation.id,
				decision,
				proposal_id: proposalId
			});
			proposals = await api.matchProposals(observation.id);
			await reef.refreshEntities();
			ui.toast(
				'success',
				decision === 'confirm'
					? 'Match confirmed'
					: decision === 'create_new'
						? `New reef entity ${reef.entity(observation.entity_id)?.code ?? ''}`
						: decision === 'reject'
							? 'Match rejected'
							: 'Left unverified',
				'Decisions are recorded; previous proposals stay browsable.'
			);
		} catch (e) {
			ui.error(e, 'Decision failed');
		} finally {
			busy = false;
		}
	}

	const entity = $derived(
		observation?.entity_id ? reef.entity(observation.entity_id) : undefined
	);
</script>

<section class="obs stack-sm">
	<button class="btn btn-ghost btn-sm head" onclick={() => (open = !open)}>
		<Icon name={open ? 'chevron-down' : 'chevron-right'} size={12} />
		Reef observation
		{#if observation}
			<span
				class="badge {observation.match_status === 'MATCHED' ||
				observation.match_status === 'NEW_ENTITY'
					? 'badge-teal'
					: 'badge-warning'}"
			>
				{entity ? entity.code : observation.match_status.toLowerCase().replace('_', ' ')}
			</span>
		{/if}
	</button>
	{#if open}
		{#if !isReef && !observation}
			<div class="reclassify">
				<p class="small muted">
					Only reef features (coral colonies, structures, landmarks) become persistent
					reef entities. Animals seen on different dives are never assumed to be the same
					individual.
				</p>
				<button class="btn btn-sm" onclick={markReef} disabled={reclassifying}>
					This is a reef feature (the detector mislabelled it)
				</button>
			</div>
		{:else}
			{#if reef.projects.length === 0}
				<p class="muted small">
					No conservation project yet. <a href="/projects">Create one</a> to assign observations
					to plots.
				</p>
			{:else}
				<div class="field">
					<label for="obs-project">Project</label>
					<select
						id="obs-project"
						class="select"
						bind:value={projectId}
						onchange={() => {
							plotId = '';
							surveyId = '';
						}}
					>
						<option value="">Choose…</option>
						{#each reef.projects as p (p.id)}<option value={p.id}>{p.name}</option
							>{/each}
					</select>
				</div>
				{#if projectId}
					<div class="row">
						<div class="field grow">
							<label for="obs-plot">Monitoring plot</label>
							<select id="obs-plot" class="select" bind:value={plotId}>
								<option value="">None / unknown</option>
								{#each reef.plotsFor(projectId) as p (p.id)}<option value={p.id}
										>{p.code}{p.name ? ` · ${p.name}` : ''}</option
									>{/each}
							</select>
						</div>
						<div class="field grow">
							<label for="obs-survey">Survey</label>
							<select id="obs-survey" class="select" bind:value={surveyId}>
								<option value="">None</option>
								{#each reef.surveysFor(projectId, plotId || null) as s (s.id)}<option
										value={s.id}
										>{s.surveyed_at
											? new Date(s.surveyed_at).toLocaleDateString()
											: 'undated'}{s.notes ? ` · ${s.notes}` : ''}</option
									>{/each}
							</select>
						</div>
					</div>
					<div class="row">
						<input
							class="input grow"
							placeholder="New survey note (optional)"
							bind:value={newSurveyNotes}
						/>
						<button class="btn btn-sm" onclick={createSurvey} disabled={creatingSurvey}
							>+ Survey</button
						>
					</div>
					<div class="row">
						<div class="field grow">
							<label for="obs-depth"
								>Depth (m) <span class="faint"
									>{observation?.depth_source === 'TELEMETRY'
										? 'from telemetry'
										: 'blank = from telemetry'}</span
								></label
							>
							<input
								id="obs-depth"
								class="input"
								type="number"
								step="0.1"
								bind:value={depth}
							/>
						</div>
						<div class="field grow">
							<label for="obs-landmarks">Landmarks</label>
							<input
								id="obs-landmarks"
								class="input"
								placeholder="big rock, frame 3"
								bind:value={landmarks}
							/>
						</div>
					</div>
					<div class="field">
						<span class="field-label"
							>Condition (what you can see; never a measurement)</span
						>
						<ul class="conditions">
							{#each CONDITION_FIELDS as f (f)}
								<li>
									<label class="row small"
										><input
											type="checkbox"
											checked={condition[f]?.flag ?? false}
											onchange={() => toggleCondition(f)}
										/>
										{CONDITION_LABELS[f]}</label
									>
									{#if f === 'possible_bleaching' && bleaching?.flag && !condition[f]?.flag}
										<div class="row small suggestion">
											<span class="badge badge-warning"
												>AI suggestion · unverified</span
											>
											<span class="muted"
												>looks bleached (score {bleaching.score.toFixed(
													2
												)}). Apply only if you can see it.</span
											>
											<button
												class="btn btn-ghost btn-sm"
												onclick={applyBleachingSuggestion}>Apply</button
											>
										</div>
									{/if}
									{#if condition[f]?.flag}
										<input
											class="input"
											placeholder="note"
											value={condition[f]?.note ?? ''}
											oninput={(e) => noteCondition(f, e.currentTarget.value)}
										/>
									{/if}
								</li>
							{/each}
						</ul>
					</div>
					<div class="field">
						<label for="obs-coverage"
							>Coverage note <span class="faint">(what was and was not visible)</span
							></label
						>
						<input
							id="obs-coverage"
							class="input"
							bind:value={coverage}
							placeholder="e.g. only the left half of the colony is in frame"
						/>
					</div>
					<div class="field">
						<label for="obs-notes">Notes</label>
						<textarea id="obs-notes" class="textarea" bind:value={notes}></textarea>
					</div>
					<div class="row">
						<button class="btn btn-primary btn-sm" onclick={save} disabled={busy}
							>{observation ? 'Update observation' : 'Save observation'}</button
						>
						{#if observation}
							<button
								class="btn btn-sm"
								onclick={findMatches}
								disabled={busy || matching}
							>
								{#if matching}<span class="spinner"></span>{:else}<Icon
										name="search"
										size={12}
									/>{/if} Find matches
							</button>
						{/if}
					</div>
				{/if}
			{/if}

			{#if observation}
				{#if entity}
					<div class="linked">
						<Icon name="check" size={14} />
						<span class="grow"
							>Linked to <a href="/reef/{entity.id}"
								><strong>{entity.code}</strong>{entity.name
									? ` · ${entity.name}`
									: ''}</a
							>
							({observation.match_status === 'NEW_ENTITY'
								? 'new entity'
								: 'confirmed match'})</span
						>
						{#if entity.thumbnail_path}<img
								src={fileUrl(entity.thumbnail_path)}
								alt=""
							/>{/if}
					</div>
				{/if}
				<div class="row small">
					<span class="muted">Scores by</span>
					{#each Object.keys(MATCH_METHOD_LABELS) as m (m)}
						<button
							class="chip"
							class:on={method === m}
							onclick={() => (method = m as MatchMethod)}
							>{MATCH_METHOD_LABELS[m as MatchMethod]}</button
						>
					{/each}
				</div>
				<MatchCandidates
					proposals={proposals.filter((p) => p.method === method)}
					{busy}
					onconfirm={(id) => decide('confirm', id)}
					onreject={(id) => decide('reject', id)}
				/>
				<div class="row wrap">
					<button class="btn btn-sm" onclick={() => decide('create_new')} disabled={busy}
						>Create new reef entity</button
					>
					<button
						class="btn btn-sm btn-ghost"
						onclick={() => decide('leave_unverified')}
						disabled={busy}>Leave unverified</button
					>
				</div>
				<p class="faint tiny">
					Scores are ranked similarities with component breakdowns, not identity proof.
					Nothing is merged without your decision.
				</p>
			{/if}
		{/if}
	{/if}
</section>

<style>
	.stack-sm {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.head {
		justify-content: flex-start;
		gap: var(--space-2);
	}
	.small {
		font-size: var(--text-sm);
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.wrap {
		flex-wrap: wrap;
	}
	.field-label {
		font-size: var(--text-xs);
		font-weight: 600;
		color: var(--text-muted);
		text-transform: uppercase;
		letter-spacing: 0.05em;
	}
	.conditions {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.3rem;
	}
	.suggestion {
		flex-wrap: wrap;
		gap: 0.4rem;
		margin: 0.15rem 0 0.25rem 1.4rem;
	}
	.chip {
		border: 1px solid var(--border);
		background: var(--bg-panel);
		border-radius: var(--radius-pill);
		padding: 0.1rem 0.5rem;
		font-size: var(--text-xs);
		cursor: pointer;
	}
	.chip.on {
		background: var(--accent-soft);
		color: var(--accent);
		border-color: transparent;
	}
	.linked {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-3);
		background: var(--teal-soft);
		color: var(--teal);
		border-radius: var(--radius-md);
		font-size: var(--text-sm);
	}
	.linked img {
		width: 3rem;
		height: 2rem;
		object-fit: cover;
		border-radius: 0.25rem;
	}
</style>
