<script lang="ts">
	import type { AnalysisRun, MediaAsset } from '@reefchronicle/shared-types';
	import * as api from '$lib/api/library';
	import { jobs, stageLabel } from '$lib/state/jobs.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';

	let { asset }: { asset: MediaAsset } = $props();

	let runs = $state<AnalysisRun[]>([]);
	let categories = $state<string[]>([]);
	let editingCategories = $state(false);
	let categoryDraft = $state('');
	let starting = $state(false);

	const job = $derived(
		jobs.active.find(
			(j) =>
				j.kind === 'analyze_video' &&
				j.subject_type === 'MEDIA' &&
				j.subject_id === asset.id
		)
	);
	const lastRun = $derived(runs[0]);

	async function refresh() {
		try {
			[runs, categories] = await Promise.all([
				api.analysisRuns(asset.id),
				api.getDetectionCategories()
			]);
		} catch {
			/* ignore */
		}
	}
	$effect(() => {
		void asset.id;
		void refresh();
	});
	$effect(() => {
		// Refresh run list when the active job finishes.
		if (!job) void refresh();
	});

	async function start() {
		starting = true;
		try {
			await api.analyzeMedia({ media_id: asset.id });
			ui.toast(
				'info',
				'AI analysis started',
				'Detection, tracking and identification run locally. Progress is shown here and in Processing.'
			);
		} catch (e) {
			ui.error(e, 'Could not start analysis');
		} finally {
			starting = false;
		}
	}

	async function saveCategories() {
		try {
			categories = await api.setDetectionCategories(categoryDraft.split(/[\n,]/));
			editingCategories = false;
		} catch (e) {
			ui.error(e, 'Could not save categories');
		}
	}
</script>

<div class="analysis stack-sm">
	{#if job}
		<div class="running">
			<div class="row">
				<span class="spinner"></span>
				<strong class="grow">{stageLabel(job)}</strong>
				<span class="mono small">{Math.round(job.progress * 100)}%</span>
				<button class="btn btn-sm" onclick={() => jobs.cancel(job.id)}>Cancel</button>
			</div>
			<div class="progress">
				<span style:width="{Math.round(job.progress * 100)}%"></span>
			</div>
			{#if job.message}<p class="faint tiny">{job.message}</p>{/if}
		</div>
	{:else}
		<div class="row wrap">
			<button
				class="btn btn-primary btn-sm"
				onclick={start}
				disabled={starting || asset.file_status === 'MISSING'}
			>
				{#if starting}<span class="spinner"></span>{:else}<Icon
						name="search"
						size={12}
					/>{/if}
				{lastRun ? 'Re-run AI analysis' : 'Run AI analysis'}
			</button>
			<button
				class="btn btn-ghost btn-sm"
				onclick={() => {
					editingCategories = !editingCategories;
					categoryDraft = categories.join(', ');
				}}
			>
				Categories ({categories.length})
			</button>
		</div>
		{#if lastRun}
			<p class="faint tiny">
				Last run {new Date(lastRun.created_at).toLocaleString()}: {lastRun.status.toLowerCase()},
				{lastRun.encounter_count} encounters from {lastRun.detection_count} detections{lastRun.mock
					? ' (mock adapters)'
					: ''}.
				{#if lastRun.error}<span class="danger">{lastRun.error}</span>{/if}
			</p>
		{/if}
	{/if}
	{#if editingCategories}
		<div class="field">
			<label for="cats">Detection categories (open vocabulary, comma separated)</label>
			<textarea id="cats" class="textarea" bind:value={categoryDraft}></textarea>
			<div class="row">
				<button class="btn btn-sm btn-primary" onclick={saveCategories}>Save</button>
				<button class="btn btn-sm btn-ghost" onclick={() => (editingCategories = false)}
					>Cancel</button
				>
			</div>
		</div>
	{/if}
</div>

<style>
	.stack-sm {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.running {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		padding: var(--space-2) var(--space-3);
		border-radius: var(--radius-md);
		background: var(--accent-soft);
	}
	.small {
		font-size: var(--text-xs);
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.wrap {
		flex-wrap: wrap;
	}
	.danger {
		color: var(--coral-ink);
	}
</style>
