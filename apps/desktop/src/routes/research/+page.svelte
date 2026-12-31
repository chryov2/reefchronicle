<script lang="ts">
	import { onMount } from 'svelte';
	import { open } from '@tauri-apps/plugin-dialog';
	import { openPath, revealItemInDir } from '@tauri-apps/plugin-opener';
	import type { Job } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { call } from '$lib/api/client';
	import { jobs } from '$lib/state/jobs.svelte';
	import { ui } from '$lib/state/ui.svelte';

	interface ExportResult {
		dataset_path: string;
		observations: number;
		entities: number;
		surveys: number;
		skipped_unconfirmed: number;
		with_embeddings: number;
	}
	interface MethodStats {
		n_queries: number;
		n_true_in_gallery: number;
		top1_accuracy: number | null;
		top3_accuracy: number | null;
		precision: number | null;
		recall: number | null;
		false_matches: number;
		missed_matches: number;
		mean_time_ms: number | null;
		top1_ci: [number | null, number | null];
	}
	interface ValidationResult {
		summary: {
			dataset: {
				observations: number;
				surveys: number;
				entities: number;
				evaluable_queries: number;
				synthetic: boolean;
				ground_truth_sources: string[];
			};
			protocol: Record<string, unknown>;
			methods: Record<string, MethodStats>;
			comparisons: {
				C_minus_A_top1: {
					n: number;
					difference: number | null;
					ci_low: number | null;
					ci_high: number | null;
					mcnemar_p?: number | null;
				};
			};
			human_review_time_s: { n: number; mean: number | null; note: string };
			warnings: string[];
		};
		files: Record<string, string>;
	}

	const LABELS: Record<string, string> = {
		APPEARANCE_ONLY: 'A · appearance only',
		LOCATION_ONLY: 'B · location only',
		COMBINED: 'C · combined'
	};

	let exported = $state<ExportResult | null>(null);
	let datasetPath = $state<string | null>(null);
	let threshold = $state(50);
	let gallery = $state<'earlier' | 'other_surveys'>('earlier');
	let runs = $state<Job[]>([]);
	let selectedRun = $state<string | null>(null);
	let result = $state<ValidationResult | null>(null);
	let busy = $state<string | null>(null);

	async function loadRuns() {
		runs = await call<Job[]>('validation_runs');
		const done = runs.find((r) => r.status === 'SUCCEEDED');
		if (!selectedRun && done) await show(done.id);
	}
	onMount(loadRuns);
	// Refresh when a validation job finishes.
	const activeRun = $derived(jobs.active.find((j) => j.kind === 'validate_matching'));
	let wasActive = false;
	$effect(() => {
		if (activeRun) wasActive = true;
		else if (wasActive) {
			wasActive = false;
			void loadRuns().then(() => runs[0] && show(runs[0].id));
		}
	});

	async function show(id: string) {
		selectedRun = id;
		try {
			result = await call<ValidationResult>('validation_result', { jobId: id });
		} catch {
			result = null;
		}
	}

	async function doExport() {
		busy = 'export';
		try {
			exported = await call<ExportResult>('export_validation_dataset', { projectId: null });
			datasetPath = exported.dataset_path;
		} catch (e) {
			ui.error(e, 'Export failed');
		} finally {
			busy = null;
		}
	}

	async function chooseDataset() {
		const picked = await open({
			multiple: false,
			filters: [{ name: 'Dataset', extensions: ['json', 'csv'] }]
		});
		if (picked && !Array.isArray(picked)) {
			datasetPath = picked;
			exported = null;
		}
	}

	async function runValidation() {
		if (!datasetPath) return;
		busy = 'run';
		try {
			await call<string>('run_validation', { datasetPath, threshold, gallery });
			ui.toast(
				'info',
				'Evaluation started',
				'Runs locally on this computer; results appear below.'
			);
			await loadRuns();
		} catch (e) {
			ui.error(e, 'Could not start evaluation');
		} finally {
			busy = null;
		}
	}

	const pct = (v: number | null | undefined) => (v == null ? 'n/a' : `${(v * 100).toFixed(1)}%`);
	const comp = $derived(result?.summary.comparisons.C_minus_A_top1);
</script>

<TopBar crumbs={[{ label: 'Research' }]} />

<div class="page scroll">
	<header>
		<h1>Re-identification research</h1>
		<p class="muted question">
			Does combining local reef position and visual appearance improve long-term coral
			re-identification compared with visual appearance alone?
		</p>
	</header>

	<section class="panel">
		<div class="panel-header"><h3>1 · Ground-truth dataset</h3></div>
		<div class="panel-body stack">
			<p class="small muted">
				Only observations whose reef-entity link was confirmed by a person (matched, or
				created as a new entity) are exported. Unreviewed AI proposals are excluded.
				Observations are grouped by survey (or dive) so a dive never appears on both sides
				of a comparison.
			</p>
			<div class="row wrap">
				<button class="btn btn-primary" onclick={doExport} disabled={busy !== null}>
					{#if busy === 'export'}<span class="spinner"></span>{:else}<Icon
							name="import"
						/>{/if} Export from my reef observations
				</button>
				<button class="btn" onclick={chooseDataset}
					>Use a dataset file (.json / .csv)…</button
				>
			</div>
			{#if exported}
				<dl class="kv">
					<dt>Observations</dt>
					<dd>
						{exported.observations} ({exported.skipped_unconfirmed} unconfirmed skipped)
					</dd>
					<dt>Entities</dt>
					<dd>{exported.entities}</dd>
					<dt>Surveys / dives</dt>
					<dd>{exported.surveys}</dd>
					<dt>With embeddings</dt>
					<dd>{exported.with_embeddings}</dd>
				</dl>
			{/if}
			{#if datasetPath}
				<p class="row small">
					<span class="mono truncate grow selectable" title={datasetPath}
						>{datasetPath}</span
					>
					<button
						class="btn btn-ghost btn-sm"
						onclick={() => revealItemInDir(datasetPath!)}
						><Icon name="reveal" size={12} /></button
					>
				</p>
			{/if}
			<details class="small">
				<summary>Dataset format for your own data</summary>
				<p class="muted">
					JSON list or CSV with <code
						>observation_id, survey_id, observed_at, true_entity_id</code
					>, plus optional
					<code
						>plot_id, depth_m, embedding_path, shape, taxon_genus, landmarks,
						review_time_s, ground_truth_source</code
					>. The true entity must be established independently of the methods (tags,
					expert matching).
				</p>
			</details>
		</div>
	</section>

	<section class="panel">
		<div class="panel-header"><h3>2 · Run the comparison</h3></div>
		<div class="panel-body stack">
			<div class="row wrap">
				<label class="field">
					<span class="lbl">Decision threshold (0–100)</span>
					<input class="input" type="number" min="0" max="100" bind:value={threshold} />
				</label>
				<label class="field">
					<span class="lbl">Gallery</span>
					<select class="select" bind:value={gallery}>
						<option value="earlier">Earlier surveys only (longitudinal)</option>
						<option value="other_surveys">All other surveys</option>
					</select>
				</label>
				<button
					class="btn btn-primary"
					onclick={runValidation}
					disabled={!datasetPath || busy !== null || !!activeRun}
				>
					{#if activeRun || busy === 'run'}<span class="spinner"></span>{/if} Evaluate methods
					A, B and C
				</button>
			</div>
			{#if activeRun}
				<div class="progress">
					<span style:width="{Math.round(activeRun.progress * 100)}%"></span>
				</div>
			{/if}
		</div>
	</section>

	<section class="panel">
		<div class="panel-header">
			<h3>3 · Results</h3>
			{#if runs.length > 1}
				<select
					class="select runs"
					value={selectedRun}
					onchange={(e) => show(e.currentTarget.value)}
				>
					{#each runs as r (r.id)}
						<option value={r.id}
							>{new Date(r.created_at).toLocaleString()} · {r.status.toLowerCase()}</option
						>
					{/each}
				</select>
			{/if}
		</div>
		<div class="panel-body stack">
			{#if !result}
				<EmptyState
					icon="search"
					title="No results yet"
					description="Export or choose a dataset, then run the evaluation. Results are computed only from your data."
					compact
				/>
			{:else}
				{#if result.summary.warnings.length}
					<ul class="warnings">
						{#each result.summary.warnings as w, i (i)}<li>
								<Icon name="warning" size={12} />
								{w}
							</li>{/each}
					</ul>
				{/if}
				<table class="results">
					<thead>
						<tr
							><th>Method</th><th>Top-1 (95% CI)</th><th>Top-3</th><th>Precision</th
							><th>Recall</th><th>False</th><th>Missed</th><th>ms/query</th></tr
						>
					</thead>
					<tbody>
						{#each Object.entries(result.summary.methods) as [m, s] (m)}
							<tr>
								<td>{LABELS[m] ?? m}</td>
								<td>
									<span class="bar"
										><span style:width={pct(s.top1_accuracy)}></span></span
									>
									{pct(s.top1_accuracy)}
									{#if s.top1_ci[0] != null}<span class="faint">
											({pct(s.top1_ci[0])}–{pct(s.top1_ci[1])})</span
										>{/if}
								</td>
								<td>{pct(s.top3_accuracy)}</td>
								<td>{pct(s.precision)}</td>
								<td>{pct(s.recall)}</td>
								<td>{s.false_matches}</td>
								<td>{s.missed_matches}</td>
								<td class="mono">{s.mean_time_ms?.toFixed(2) ?? '—'}</td>
							</tr>
						{/each}
					</tbody>
				</table>
				{#if comp}
					<p class="answer">
						{#if comp.difference == null}
							Not enough paired queries to compare C with A.
						{:else}
							C vs A on {comp.n} paired queries: top-1 changed by
							<strong
								>{comp.difference >= 0 ? '+' : ''}{(comp.difference * 100).toFixed(
									1
								)} points</strong
							>
							{#if comp.ci_low != null && comp.ci_high != null}
								(95% CI {(comp.ci_low * 100).toFixed(1)} to {(
									comp.ci_high * 100
								).toFixed(1)}).
								{comp.ci_low > 0 || comp.ci_high < 0
									? 'The interval excludes zero.'
									: 'The interval includes zero: no reliable difference in this dataset.'}
							{/if}
						{/if}
					</p>
				{/if}
				<p class="faint small">
					{result.summary.dataset.observations} observations · {result.summary.dataset
						.entities} entities ·
					{result.summary.dataset.surveys} surveys · {result.summary.dataset
						.evaluable_queries} evaluable queries. Review time: {result.summary
						.human_review_time_s.mean != null
						? `${result.summary.human_review_time_s.mean.toFixed(1)} s mean (${result.summary.human_review_time_s.n})`
						: result.summary.human_review_time_s.note}
				</p>
				<div class="row wrap">
					<button class="btn btn-sm" onclick={() => openPath(result!.files.report_html)}
						><Icon name="reveal" size={12} /> Open report with charts</button
					>
					<button
						class="btn btn-sm"
						onclick={() => revealItemInDir(result!.files.summary_csv)}
						>Show CSV files</button
					>
				</div>
			{/if}
		</div>
	</section>
</div>

<style>
	.page {
		flex: 1;
		/* Limits the text width while the scrollbar stays at the window edge. */
		padding: var(--space-5) max(var(--space-6), 100% - 68rem) var(--space-5) var(--space-6);
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
	.question {
		font-size: var(--text-lg);
		max-width: 50rem;
	}
	.small {
		font-size: var(--text-sm);
	}
	.wrap {
		flex-wrap: wrap;
		align-items: flex-end;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}
	.lbl {
		font-size: var(--text-xs);
		color: var(--text-muted);
		font-weight: 600;
	}
	.runs {
		width: auto;
	}
	.warnings {
		list-style: none;
		margin: 0;
		padding: var(--space-2) var(--space-3);
		background: rgba(228, 162, 27, 0.12);
		border-radius: var(--radius-md);
		color: var(--warning);
		font-size: var(--text-sm);
	}
	.results {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-sm);
	}
	.results th,
	.results td {
		text-align: left;
		padding: 0.4rem 0.5rem;
		border-bottom: 1px solid var(--border);
	}
	.bar {
		display: inline-block;
		width: 3.75rem;
		height: 0.375rem;
		background: var(--bg-sunken);
		border-radius: 3px;
		overflow: hidden;
		vertical-align: middle;
		margin-right: 0.375rem;
	}
	.bar > span {
		display: block;
		height: 100%;
		background: var(--teal);
	}
	.answer {
		padding: var(--space-3);
		background: var(--accent-soft);
		border-radius: var(--radius-md);
	}
	code {
		font-family: var(--font-mono);
		font-size: 0.85em;
	}
</style>
