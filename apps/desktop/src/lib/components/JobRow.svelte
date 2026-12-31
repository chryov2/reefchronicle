<script lang="ts">
	import type { Job } from '@reefchronicle/shared-types';
	import { jobs, jobLabel, stageLabel } from '$lib/state/jobs.svelte';
	import { library } from '$lib/state/library.svelte';
	import Icon from './Icon.svelte';

	let { job }: { job: Job } = $props();

	const subject = $derived(
		job.subject_type === 'MEDIA' && job.subject_id ? library.media[job.subject_id] : undefined
	);
	const active = $derived(job.status === 'QUEUED' || job.status === 'RUNNING');
	const badge = $derived(
		job.status === 'SUCCEEDED'
			? 'badge-success'
			: job.status === 'FAILED'
				? 'badge-coral'
				: job.status === 'CANCELLED'
					? ''
					: 'badge-accent'
	);
</script>

<div class="job">
	<div class="row">
		<span class="badge {badge}">{job.status.toLowerCase()}</span>
		<span class="title truncate grow">
			{jobLabel(job)}
			{#if subject}
				· <a href="/media/{subject.id}">{subject.file_name}</a>
			{:else if job.subject_id}
				· <span class="mono faint">{job.subject_id.slice(0, 8)}</span>
			{/if}
		</span>
		<span class="muted small">{stageLabel(job)}</span>
		{#if active}
			<button class="btn btn-sm" onclick={() => jobs.cancel(job.id)}
				><Icon name="x" size={12} /> Cancel</button
			>
		{:else if job.status !== 'SUCCEEDED'}
			<button class="btn btn-sm" onclick={() => jobs.retry(job.id)}
				><Icon name="refresh" size={12} /> Retry</button
			>
		{/if}
	</div>
	{#if active}
		<div class="progress" class:indeterminate={job.status === 'QUEUED'}>
			<span style:width="{Math.round(job.progress * 100)}%"></span>
		</div>
	{/if}
	{#if job.error}
		<p class="error small selectable">{job.error}</p>
	{/if}
	<p class="faint tiny mono">
		{job.id.slice(0, 8)} · attempt {job.attempts} · {new Date(
			job.updated_at
		).toLocaleTimeString()}
	</p>
</div>

<style>
	.job {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: var(--space-3) var(--space-4);
		border-bottom: 1px solid var(--border);
	}
	.title {
		font-size: var(--text-sm);
		font-weight: 500;
	}
	.small {
		font-size: var(--text-xs);
	}
	.tiny {
		font-size: var(--text-2xs);
	}
	.error {
		color: var(--coral-ink);
	}
</style>
