<script lang="ts">
	import type { WorkerStatus } from '@reefchronicle/shared-types';
	import { formatBytes } from '@reefchronicle/shared-types';
	import * as api from '$lib/api/library';
	import { jobs } from '$lib/state/jobs.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';

	interface ModelSpec {
		id: string;
		role: string;
		family: string;
		checkpoint?: string;
		version?: string;
		license?: string;
		source_url?: string;
		size_bytes?: number;
		installed: boolean;
		path?: string;
	}

	let status = $state<WorkerStatus | null>(null);
	let health = $state<Record<string, unknown> | null>(null);
	let hardware = $state<Record<string, unknown> | null>(null);
	let models = $state<ModelSpec[]>([]);
	let modelsDir = $state('');
	let adapters = $state<
		Record<string, { id?: string; mock?: boolean; ready?: boolean; reason?: string }>
	>({});
	let error = $state<string | null>(null);
	let loading = $state(false);

	async function refresh() {
		loading = true;
		error = null;
		try {
			status = await api.workerStatus();
			health = await api.workerHealthLive();
			const [hw, m, a] = await Promise.all([
				api.workerHardware(),
				api.workerModels(),
				api.workerAdapters()
			]);
			hardware = hw;
			models = m.models as unknown as ModelSpec[];
			modelsDir = m.models_dir;
			adapters = a as typeof adapters;
			status = await api.workerStatus();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
			status = await api.workerStatus().catch(() => null);
		} finally {
			loading = false;
		}
	}

	async function install(m: ModelSpec) {
		try {
			await api.installModel(m.id);
			ui.toast(
				'info',
				`Downloading ${m.id}`,
				`${formatBytes(m.size_bytes)} from ${m.source_url ?? 'Hugging Face'} (${m.license ?? 'see docs'}). Progress in Processing.`
			);
		} catch (e) {
			ui.error(e, 'Could not start download');
		}
	}

	async function restart() {
		try {
			status = await api.workerRestart();
			await refresh();
		} catch (e) {
			ui.error(e, 'Restart failed');
		}
	}

	const installing = $derived(
		new Set(jobs.active.filter((j) => j.kind === 'model_install').map((j) => j.subject_id))
	);
	$effect(() => {
		// Re-read the catalogue when a download finishes.
		void installing.size;
		if (health) void refresh();
	});

	const avail = $derived((hardware?.available ?? {}) as Record<string, boolean>);
	const roles = [
		'detector',
		'segmenter',
		'tracker',
		'taxonomy_classifier',
		'embedding_extractor',
		'reidentifier'
	];
</script>

<div class="stack">
	<div class="row">
		<button class="btn btn-sm" onclick={refresh} disabled={loading}>
			{#if loading}<span class="spinner"></span>{:else}<Icon name="refresh" size={12} />{/if}
			{health ? 'Refresh' : 'Connect to worker'}
		</button>
		{#if status?.running}<span class="badge badge-success">running</span>{:else if status}<span
				class="badge">stopped</span
			>{/if}
		<button class="btn btn-sm btn-ghost" onclick={restart} disabled={loading}>Restart</button>
	</div>
	{#if error}<p class="danger small selectable">{error}</p>{/if}
	{#if status?.last_error && !error}<p class="danger small selectable">
			{status.last_error}
		</p>{/if}

	{#if health}
		<dl class="kv">
			<dt>Worker</dt>
			<dd>
				{health.worker_version} · Python {health.python_version} · protocol v{health.protocol_version}
			</dd>
			<dt>Device</dt>
			<dd>
				<strong>{String(hardware?.device ?? health.device ?? '?').toUpperCase()}</strong>
				{#if hardware?.device_name}
					· {hardware.device_name}{/if}
				<span class="faint">
					(CUDA {avail.cuda ? 'yes' : 'no'}, MPS {avail.mps ? 'yes' : 'no'})</span
				>
			</dd>
			<dt>PyTorch</dt>
			<dd>
				{hardware?.torch_installed
					? `${hardware.torch_version}`
					: 'not installed — run `uv sync --extra ml` in services/ai-worker'}
			</dd>
			<dt>Adapters</dt>
			<dd>
				{#if health.mock}
					<span class="badge badge-warning"
						>mock only — results are demonstration data</span
					>
				{:else}
					<span class="badge badge-teal">real models</span>
				{/if}
			</dd>
			<dt>Models dir</dt>
			<dd class="mono selectable truncate" title={modelsDir}>{modelsDir}</dd>
		</dl>

		<h4>Adapters in use</h4>
		<ul class="plain small">
			{#each roles as role (role)}
				{@const a = adapters[role]}
				<li class="row">
					<span class="role">{role.replace('_', ' ')}</span>
					<span class="grow">{a?.id ?? '—'}</span>
					{#if a?.mock}<span class="badge badge-warning">mock</span
						>{:else if a?.ready}<span class="badge badge-success">ready</span
						>{:else}<span class="badge badge-coral" title={a?.reason}>not ready</span
						>{/if}
				</li>
			{/each}
		</ul>

		<h4>Model catalogue</h4>
		<p class="muted small">
			Downloads are explicit and bounded. Sources and licenses are listed in
			docs/ai/models.md.
		</p>
		<ul class="plain small models">
			{#each models as m (m.id)}
				<li class="row">
					<div class="grow">
						<div>
							<strong>{m.id}</strong>
							<span class="faint">{m.role.replace('_', ' ')}</span>
						</div>
						<div class="faint">
							{m.family}{m.checkpoint ? ` · ${m.checkpoint}` : ''} · {formatBytes(
								m.size_bytes
							)} · {m.license ?? 'license: see docs'}
						</div>
					</div>
					{#if m.installed}
						<span class="badge badge-success">installed</span>
					{:else if installing.has(m.id)}
						<span class="badge badge-accent"
							><span class="spinner"></span> downloading</span
						>
					{:else}
						<button class="btn btn-sm" onclick={() => install(m)}
							><Icon name="import" size={12} /> Install</button
						>
					{/if}
				</li>
			{/each}
		</ul>
	{:else if !loading && !error}
		<p class="muted small">
			The Python worker runs detection, segmentation and identification locally. Connect to
			see hardware, adapters and installed models.
		</p>
	{/if}
</div>

<style>
	.small {
		font-size: var(--text-sm);
	}
	.danger {
		color: var(--danger);
	}
	.plain {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}
	.role {
		width: 11rem;
		color: var(--text-muted);
		text-transform: capitalize;
	}
	.models li {
		padding: 0.4rem 0;
		border-top: 1px solid var(--border);
	}
</style>
