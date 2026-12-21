<script lang="ts">
	import type { Encounter, Identification, Review } from '@reefchronicle/shared-types';
	import {
		ENCOUNTER_KIND_LABELS,
		TAXONOMIC_RANKS,
		VERIFICATION_LABELS,
		formatTimecode
	} from '@reefchronicle/shared-types';
	import * as api from '$lib/api/library';
	import { fileUrl, type LookAlike } from '$lib/api/library';
	import { encounters } from '$lib/state/encounters.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';
	import BiologyPanel from './BiologyPanel.svelte';
	import ObservationPanel from './ObservationPanel.svelte';

	let { encounter, onseek }: { encounter: Encounter; onseek?: (t: number) => void } = $props();

	let history = $state<Identification[]>([]);
	let reviews = $state<Review[]>([]);
	let showHistory = $state(false);
	let correcting = $state(false);
	let busy = $state(false);
	let correctName = $state('');
	let correctRank = $state<string>('species');
	let correctCommon = $state('');
	let rationale = $state('');
	let notesDraft = $state('');
	let expertMode = $state(false);
	/** Look-alikes offered for the name given here; null until looked up. */
	let lookalikes = $state<LookAlike[] | null>(null);
	let picked = $state<Record<string, boolean>>({});
	let lookBusy = $state(false);
	const encounterId = $derived(encounter.id);
	$effect(() => {
		void encounterId;
		lookalikes = null;
	});

	$effect(() => {
		notesDraft = encounter.notes ?? '';
		correcting = false;
		showHistory = false;
	});
	$effect(() => {
		if (!showHistory) return;
		const id = encounter.id;
		Promise.all([api.identificationHistory(id), api.encounterReviews(id)])
			.then(([h, r]) => {
				history = h;
				reviews = r;
			})
			.catch(() => {});
	});

	const ident = $derived(encounter.identification);
	const ranks = $derived(
		TAXONOMIC_RANKS.map((r) => ({ rank: r, claim: ident?.ranks?.[r] ?? null })).filter(
			(x) => x.claim
		)
	);
	const track = $derived(encounters.trackFor(encounter));
	const stateBadge = $derived(
		encounter.verification_state === 'REJECTED'
			? 'badge-coral'
			: encounter.verification_state === 'AI_UNVERIFIED'
				? 'badge-warning'
				: 'badge-success'
	);

	// Only a name the person gave or confirmed can be passed on to look-alikes.
	const canApply = $derived(
		!!ident &&
			ident.source !== 'AI' &&
			encounter.verification_state !== 'REJECTED' &&
			!encounter.mock
	);
	const pickedIds = $derived(
		(lookalikes ?? []).map((l) => l.encounter.id).filter((id) => picked[id])
	);

	async function loadLookalikes() {
		const id = encounter.id;
		lookBusy = true;
		try {
			const found = await api.findLookalikes(id);
			if (id !== encounter.id) return;
			picked = Object.fromEntries(found.map((l) => [l.encounter.id, true]));
			lookalikes = found;
		} catch (e) {
			ui.error(e, 'Could not look for look-alikes');
		} finally {
			lookBusy = false;
		}
	}

	async function applyToLookalikes() {
		const name = ident?.display_name ?? '';
		lookBusy = true;
		try {
			const updated = await api.applyIdentification(
				encounter.id,
				pickedIds,
				expertMode ? 'EXPERT' : undefined
			);
			for (const e of updated) encounters.upsert(e);
			lookalikes = null;
			ui.toast(
				'success',
				`${updated.length} ${updated.length === 1 ? 'encounter' : 'encounters'} named ${name}`,
				'Recorded as your confirmations, with this encounter as the source; the AI proposals are kept.'
			);
		} catch (e) {
			ui.error(e, 'Could not apply the name');
		} finally {
			lookBusy = false;
		}
	}

	async function act(action: 'confirm' | 'reject' | 'correct') {
		busy = true;
		try {
			const updated = await api.reviewIdentification({
				encounter_id: encounter.id,
				action,
				display_name: action === 'correct' ? correctName.trim() : undefined,
				display_rank: action === 'correct' ? correctRank : undefined,
				common_name:
					action === 'correct' && correctCommon.trim() ? correctCommon.trim() : undefined,
				rationale: rationale.trim() || undefined,
				reviewer_role: expertMode ? 'EXPERT' : undefined
			});
			encounters.upsert(updated);
			correcting = false;
			rationale = '';
			ui.toast(
				'success',
				action === 'confirm'
					? 'Identification confirmed'
					: action === 'reject'
						? 'Identification rejected'
						: 'Identification corrected',
				'Recorded in the review history; the AI proposal is kept.'
			);
			if (action !== 'reject' && !updated.mock) await loadLookalikes();
		} catch (e) {
			ui.error(e, 'Review failed');
		} finally {
			busy = false;
		}
	}

	async function togglePassport() {
		busy = true;
		try {
			encounters.upsert(
				await api.setEncounterPassport(encounter.id, !encounter.passport_added_at)
			);
		} catch (e) {
			ui.error(e, 'Could not update passport');
		} finally {
			busy = false;
		}
	}

	async function saveNotes() {
		if ((encounter.notes ?? '') === notesDraft) return;
		try {
			encounters.upsert(await api.setEncounterNotes(encounter.id, notesDraft.trim() || null));
		} catch (e) {
			ui.error(e, 'Could not save notes');
		}
	}

	async function remove() {
		if (
			!confirm(
				'Remove this encounter? Its track geometry stays on disk until the analysis is re-run.'
			)
		)
			return;
		try {
			await api.deleteEncounter(encounter.id);
			encounters.remove(encounter.id);
		} catch (e) {
			ui.error(e, 'Could not remove');
		}
	}

	const pct = (v: number) => `${Math.round(v * 100)}%`;
</script>

<div class="stack inspector">
	<header class="stack-sm">
		<div class="row">
			<h3 class="grow truncate">{ident?.display_name ?? encounter.category}</h3>
			<span class="badge {stateBadge}"
				>{VERIFICATION_LABELS[encounter.verification_state]}</span
			>
		</div>
		{#if ident?.common_name}<p class="muted">{ident.common_name}</p>{/if}
		<div class="row small muted wrap">
			<span class="badge">{ENCOUNTER_KIND_LABELS[encounter.kind]}</span>
			<span>{encounter.category}</span>
			<button class="link mono" onclick={() => onseek?.(encounter.start_s)}
				>{formatTimecode(encounter.start_s)}</button
			>
			<span>→</span>
			<button class="link mono" onclick={() => onseek?.(encounter.end_s)}
				>{formatTimecode(encounter.end_s)}</button
			>
			{#if encounter.mock}<span class="badge badge-warning">demonstration data</span>{/if}
			{#if encounter.condition_suggestion?.flags.possible_bleaching?.flag}
				<span
					class="badge badge-warning"
					title="AI suggestion from {encounter.condition_suggestion.provenance
						?.condition_assessor?.family ??
						'the condition assessor'}; not verified. Check the coral yourself."
					>AI: possible bleaching · unverified</span
				>
			{/if}
		</div>
	</header>

	<section>
		<h4>Identification</h4>
		{#if ident}
			<table class="ranks">
				<tbody>
					{#each ranks as { rank, claim } (rank)}
						<tr class:display={rank === ident.display_rank}>
							<th>{rank}</th>
							<td class="name">{claim?.name}</td>
							<td class="conf">
								<span class="bar"
									><span style:width={pct(claim?.confidence ?? 0)}></span></span
								>
								<span class="mono">{pct(claim?.confidence ?? 0)}</span>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<p class="faint tiny">
				{ident.source === 'AI'
					? `Proposed by ${ident.model_family ?? 'a model'}${ident.model_version ? ` (${ident.model_version})` : ''}. Scores are uncalibrated model similarities, not probabilities. Shown at the most specific confident rank.`
					: `Entered by ${ident.source === 'REVIEWER' ? 'a reviewer' : 'you'}${ident.rationale ? `: “${ident.rationale}”` : ''}.`}
			</p>
			{#if ident.alternatives?.length}
				<details class="alts">
					<summary class="small">Alternatives ({ident.alternatives.length})</summary>
					<ul class="small">
						{#each ident.alternatives.slice(0, 6) as alt, i (i)}
							<li>
								<span>{alt.name}</span>{#if alt.confidence != null}<span
										class="mono faint"
									>
										{pct(alt.confidence)}</span
									>{/if}
							</li>
						{/each}
					</ul>
				</details>
			{/if}
		{:else}
			<p class="muted small">No identification proposed. You can enter one below.</p>
		{/if}

		{#if !correcting}
			<div class="row wrap">
				<button
					class="btn btn-sm btn-primary"
					onclick={() => act('confirm')}
					disabled={busy || !ident}><Icon name="check" size={12} /> Confirm</button
				>
				<button
					class="btn btn-sm"
					onclick={() => {
						correcting = true;
						correctName = ident?.display_name ?? '';
						correctRank = ident?.display_rank ?? 'species';
					}}
					disabled={busy}>Correct…</button
				>
				<button class="btn btn-sm btn-danger" onclick={() => act('reject')} disabled={busy}
					><Icon name="x" size={12} /> Reject</button
				>
			</div>
		{:else}
			<div class="correct stack-sm">
				<div class="field">
					<label for="c-name">Scientific name or group</label>
					<input
						id="c-name"
						class="input"
						bind:value={correctName}
						placeholder="e.g. Chelonia mydas or Acropora"
					/>
				</div>
				<div class="row">
					<div class="field grow">
						<label for="c-rank">Rank</label>
						<select id="c-rank" class="select" bind:value={correctRank}>
							{#each TAXONOMIC_RANKS as r (r)}<option value={r}>{r}</option>{/each}
						</select>
					</div>
					<div class="field grow">
						<label for="c-common">Common name</label>
						<input
							id="c-common"
							class="input"
							bind:value={correctCommon}
							placeholder="optional"
						/>
					</div>
				</div>
				<div class="field">
					<label for="c-why">Why (optional, stored with the review)</label>
					<input id="c-why" class="input" bind:value={rationale} />
				</div>
				<div class="row">
					<button
						class="btn btn-sm btn-primary"
						onclick={() => act('correct')}
						disabled={busy || !correctName.trim()}>Save correction</button
					>
					<button class="btn btn-sm btn-ghost" onclick={() => (correcting = false)}
						>Cancel</button
					>
				</div>
			</div>
		{/if}
		<label
			class="row tiny muted"
			title="Reviews made in expert mode are recorded as EXPERT_VERIFIED and attributed to a reviewer role"
		>
			<input type="checkbox" bind:checked={expertMode} /> I am reviewing as a marine expert
		</label>
		{#if canApply && ident}
			<div class="looks stack-sm">
				{#if lookalikes === null}
					<button class="btn btn-sm" onclick={loadLookalikes} disabled={lookBusy}
						><Icon name="search" size={12} /> Find look-alikes in this video</button
					>
				{:else if lookalikes.length === 0}
					<p class="faint tiny">No unreviewed look-alikes in this video.</p>
				{:else}
					<p class="small">
						{lookalikes.length}
						unreviewed {lookalikes.length === 1 ? 'encounter looks' : 'encounters look'} like
						this one. Name {lookalikes.length === 1 ? 'it' : 'them'}
						<strong>{ident.display_name}</strong> too?
					</p>
					<ul class="look-list">
						{#each lookalikes as l (l.encounter.id)}
							{@const thumb = fileUrl(l.encounter.thumbnail_path)}
							<li class="row">
								<label class="row grow">
									<input type="checkbox" bind:checked={picked[l.encounter.id]} />
									<span
										class="look-thumb"
										style:background-image={thumb ? `url("${thumb}")` : null}
									></span>
									<span class="grow look-text">
										<span class="truncate"
											>{l.encounter.identification?.display_name ??
												l.encounter.category}</span
										>
										<span class="faint tiny mono"
											>{formatTimecode(l.encounter.start_s)} · {pct(
												l.similarity
											)} alike</span
										>
									</span>
								</label>
								<button
									class="btn btn-sm btn-ghost"
									title="Show it in the video"
									aria-label="Show it in the video"
									onclick={() => onseek?.(l.encounter.start_s)}
									><Icon name="play" size={12} /></button
								>
							</li>
						{/each}
					</ul>
					<div class="row">
						<button
							class="btn btn-sm btn-primary"
							onclick={applyToLookalikes}
							disabled={lookBusy || pickedIds.length === 0}
							>Name {pickedIds.length} {ident.display_name}</button
						>
						<button class="btn btn-sm btn-ghost" onclick={() => (lookalikes = null)}
							>Not now</button
						>
					</div>
					<p class="faint tiny">
						Look-alikes are matched on appearance only, so check each one. Every name
						you apply is recorded as your confirmation, with this encounter as its
						source.
					</p>
				{/if}
			</div>
		{/if}
	</section>

	{#if ident && encounter.verification_state !== 'REJECTED'}
		<BiologyPanel name={ident.display_name} aphiaId={ident.aphia_id} />
	{/if}

	<section>
		<h4>Marine Life Passport</h4>
		<button
			class="btn btn-sm"
			class:btn-primary={!encounter.passport_added_at}
			onclick={togglePassport}
			disabled={busy}
		>
			<Icon name="passport" size={12} />
			{encounter.passport_added_at ? 'In your passport · remove' : 'Add to passport'}
		</button>
		{#if encounter.verification_state === 'AI_UNVERIFIED'}
			<p class="faint tiny">
				Unverified AI sightings are listed separately in the passport until you confirm
				them.
			</p>
		{/if}
	</section>

	<section>
		<h4>Tracking</h4>
		<dl class="kv">
			<dt>Origin</dt>
			<dd>
				{track?.origin === 'MANUAL' ? 'Manual (click-to-track)' : 'Automatic detection'}
			</dd>
			<dt>Quality</dt>
			<dd>{track?.tracking_quality?.toLowerCase() ?? 'unknown'}</dd>
			<dt>Keyframes</dt>
			<dd>{track?.frame_count ?? 0}</dd>
			<dt>Detector score</dt>
			<dd>
				{encounter.confidence != null ? pct(encounter.confidence) : '—'}
				<span class="faint">(uncalibrated)</span>
			</dd>
		</dl>
	</section>

	<section>
		<h4>Notes</h4>
		<textarea
			class="textarea"
			bind:value={notesDraft}
			onblur={saveNotes}
			placeholder="Behaviour, size, condition…"></textarea>
	</section>

	<section>
		<button class="btn btn-ghost btn-sm" onclick={() => (showHistory = !showHistory)}>
			<Icon name={showHistory ? 'chevron-down' : 'chevron-right'} size={12} /> Review history
		</button>
		{#if showHistory}
			<ul class="history small">
				{#each history as h (h.id)}
					<li>
						<span class="mono faint">{new Date(h.created_at).toLocaleString()}</span>
						<span class="badge">{h.source.toLowerCase()}</span>
						<span>{h.display_name}</span>
						<span class="faint">{VERIFICATION_LABELS[h.verification_state]}</span>
					</li>
				{/each}
				{#each reviews as r (r.id)}
					<li>
						<span class="mono faint">{new Date(r.created_at).toLocaleString()}</span>
						<span class="badge badge-accent">review</span>
						<span
							>{r.from_state
								? `${VERIFICATION_LABELS[r.from_state]} → `
								: ''}{VERIFICATION_LABELS[r.to_state]}</span
						>
						{#if r.reviewer_user_id}<span class="faint"
								>by a {r.reviewer_role
									? r.reviewer_role.toLowerCase().replace(/_/g, ' ')
									: 'reviewer'}
								(received from the server)</span
							>{/if}
						{#if r.rationale}<span class="faint">“{r.rationale}”</span>{/if}
					</li>
				{/each}
				{#if history.length === 0 && reviews.length === 0}<li class="faint">
						Nothing yet
					</li>{/if}
			</ul>
		{/if}
		<button class="btn btn-ghost btn-sm btn-danger" onclick={remove}
			><Icon name="trash" size={12} /> Remove encounter</button
		>
	</section>

	<ObservationPanel {encounter} />
</div>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.stack-sm {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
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
	.link {
		background: none;
		border: none;
		padding: 0;
		color: var(--accent);
		cursor: pointer;
		font-size: inherit;
	}
	.ranks {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-sm);
	}
	.ranks th {
		text-align: left;
		font-weight: 500;
		color: var(--text-muted);
		text-transform: capitalize;
		padding: 2px 0;
		width: 5.5rem;
	}
	.ranks td {
		padding: 2px 0;
	}
	.ranks .conf {
		display: flex;
		align-items: center;
		gap: 6px;
		width: 7rem;
		font-size: var(--text-xs);
	}
	.ranks tr.display .name {
		font-weight: 700;
	}
	.bar {
		flex: 1;
		height: 5px;
		background: var(--bg-sunken);
		border-radius: 3px;
		overflow: hidden;
	}
	.bar > span {
		display: block;
		height: 100%;
		background: var(--teal);
	}
	.alts ul {
		margin: 0.25rem 0 0;
		padding-left: 1rem;
	}
	.looks {
		margin-top: var(--space-2);
	}
	.look-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		max-height: 260px;
		overflow-y: auto;
	}
	.look-list label {
		gap: var(--space-2);
		min-width: 0;
		cursor: pointer;
	}
	.look-thumb {
		flex: none;
		width: 64px;
		height: 42px;
		border-radius: var(--radius-sm);
		background: var(--bg-sunken) center / cover no-repeat;
	}
	.look-text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		font-size: 0.85em;
	}
	.correct {
		padding: var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--bg-sunken);
	}
	.history {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.history li {
		display: flex;
		gap: var(--space-2);
		flex-wrap: wrap;
		align-items: center;
	}
</style>
