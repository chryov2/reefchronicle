import type { Job } from '@reefchronicle/shared-types';
import * as api from '$lib/api/library';
import { onEvent } from '$lib/api/client';

const ACTIVE = new Set(['QUEUED', 'RUNNING']);

export const JOB_KIND_LABELS: Record<string, string> = {
	media_ingest: 'Import processing',
	analyze_video: 'AI analysis',
	track_object: 'Object tracking',
	classify_track: 'Identification',
	model_install: 'Model download'
};

export const STAGE_LABELS: Record<string, string> = {
	hash: 'Fingerprinting',
	thumbnail: 'Thumbnail',
	filmstrip: 'Filmstrip',
	proxy: 'Playback proxy',
	detect: 'Finding animals',
	group: 'Grouping sightings',
	segment: 'Outlining',
	track: 'Outlining animals',
	describe: 'Naming animals',
	classify: 'Naming animals',
	embed: 'Comparing looks',
	match: 'Comparing corals',
	finalize: 'Saving results'
};

class JobsStore {
	jobs = $state<Job[]>([]);
	loaded = $state(false);
	#unlisten: (() => void) | null = null;

	active = $derived(this.jobs.filter((j) => ACTIVE.has(j.status)));
	running = $derived(this.jobs.filter((j) => j.status === 'RUNNING'));
	failed = $derived(this.jobs.filter((j) => j.status === 'FAILED'));

	start() {
		if (this.#unlisten) return;
		this.#unlisten = onEvent<Job>('job:update', (job) => this.upsert(job));
		void this.refresh();
	}

	stop() {
		this.#unlisten?.();
		this.#unlisten = null;
	}

	async refresh() {
		this.jobs = await api.listJobs(200);
		this.loaded = true;
	}

	upsert(job: Job) {
		const i = this.jobs.findIndex((j) => j.id === job.id);
		if (i === -1) this.jobs = [job, ...this.jobs];
		else this.jobs[i] = job;
	}

	byId(id: string): Job | undefined {
		return this.jobs.find((j) => j.id === id);
	}

	/** Most recent job for a subject (e.g. the ingest job of a media asset). */
	forSubject(subjectType: string, subjectId: string): Job | undefined {
		return this.jobs
			.filter((j) => j.subject_type === subjectType && j.subject_id === subjectId)
			.sort((a, b) => b.created_at.localeCompare(a.created_at))[0];
	}

	activeForSubject(subjectType: string, subjectId: string): Job | undefined {
		return this.active.find(
			(j) => j.subject_type === subjectType && j.subject_id === subjectId
		);
	}

	async cancel(id: string) {
		this.upsert(await api.cancelJob(id));
	}

	async retry(id: string) {
		this.upsert(await api.retryJob(id));
	}

	async clearFinished() {
		await api.clearFinishedJobs();
		this.jobs = this.jobs.filter((j) => ACTIVE.has(j.status));
	}
}

export const jobs = new JobsStore();

export function jobLabel(job: Job): string {
	return JOB_KIND_LABELS[job.kind] ?? job.kind;
}

export function stageLabel(job: Job): string {
	if (job.status === 'QUEUED') return 'Queued';
	if (job.status === 'SUCCEEDED') return 'Done';
	if (job.status === 'FAILED') return 'Failed';
	if (job.status === 'CANCELLED') return 'Cancelled';
	return (job.stage && STAGE_LABELS[job.stage]) ?? job.message ?? 'Working';
}
