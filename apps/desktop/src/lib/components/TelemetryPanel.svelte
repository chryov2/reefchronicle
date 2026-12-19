<script lang="ts">
	import { open } from '@tauri-apps/plugin-dialog';
	import type {
		MediaAsset,
		TelemetryImportResult,
		TelemetryStreamRecord
	} from '@reefchronicle/shared-types';
	import { TELEMETRY_SOURCE_LABELS, formatTimecode } from '@reefchronicle/shared-types';
	import * as api from '$lib/api/library';
	import { library } from '$lib/state/library.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';
	import EmptyState from './EmptyState.svelte';

	let { diveId, media }: { diveId: string; media: MediaAsset[] } = $props();

	let streams = $state<TelemetryStreamRecord[]>([]);
	let loading = $state(true);
	let busy = $state<string | null>(null);

	async function refresh() {
		try {
			streams = await api.listTelemetry(diveId);
		} catch (e) {
			ui.error(e, 'Could not load telemetry');
		} finally {
			loading = false;
		}
	}
	$effect(() => {
		void diveId;
		loading = true;
		void refresh();
	});

	const gpmfCandidates = $derived(
		media.filter(
			(m) =>
				m.has_gpmf &&
				m.file_status === 'OK' &&
				!streams.some((s) => s.media_asset_id === m.id)
		)
	);

	function report(result: TelemetryImportResult, what: string) {
		const applied = result.applied_fields.length;
		const skipped = result.skipped_fields.length;
		const parts = [
			`${result.stream.sample_count} samples`,
			applied ? `${applied} dive-log field${applied === 1 ? '' : 's'} filled` : null,
			skipped ? `${skipped} kept (already entered)` : null,
			result.aligned_media.length
				? `${result.aligned_media.length} video${result.aligned_media.length === 1 ? '' : 's'} aligned by clock`
				: null,
			result.unaligned_media.length
				? `${result.unaligned_media.length} video${result.unaligned_media.length === 1 ? '' : 's'} need manual alignment`
				: null
		].filter(Boolean);
		ui.toast('success', what, parts.join(' · '));
		if (result.stream.warnings.length) {
			ui.toast('warning', 'Import notes', result.stream.warnings.join(' '), 9000);
		}
	}

	async function importFile() {
		const picked = await open({
			multiple: false,
			title: 'Choose a dive-computer export',
			filters: [
				{
					name: 'Dive computer files',
					extensions: ['fit', 'FIT', 'uddf', 'UDDF', 'xml', 'csv', 'CSV']
				}
			]
		});
		if (!picked || Array.isArray(picked)) return;
		busy = 'import';
		try {
			const result = await api.importTelemetryFile(diveId, picked, false);
			report(result, 'Telemetry imported');
			await Promise.all([refresh(), library.loadDive(diveId)]);
		} catch (e) {
			ui.error(e, 'Import failed');
		} finally {
			busy = null;
		}
	}

	async function extract(m: MediaAsset) {
		busy = m.id;
		try {
			const result = await api.extractVideoTelemetry(m.id);
			if (!result)
				ui.toast(
					'info',
					'No GPS samples',
					`${m.file_name} has a telemetry track but no usable GPS fixes (common underwater).`
				);
			else report(result, `Camera telemetry from ${m.file_name}`);
			await Promise.all([refresh(), library.loadDive(diveId)]);
		} catch (e) {
			ui.error(e, 'Extraction failed');
		} finally {
			busy = null;
		}
	}

	async function apply(s: TelemetryStreamRecord, overwrite: boolean) {
		busy = s.id;
		try {
			const [applied, skipped] = await api.applyTelemetryToDive(s.id, overwrite);
			ui.toast(
				'success',
				overwrite ? 'Dive log updated from telemetry' : 'Empty fields filled',
				applied.length
					? `Set ${applied.join(', ')}`
					: skipped.length
						? `Nothing changed; ${skipped.length} fields already had values`
						: 'Nothing to apply'
			);
			await library.loadDive(diveId);
		} catch (e) {
			ui.error(e, 'Could not apply telemetry');
		} finally {
			busy = null;
		}
	}

	async function remove(s: TelemetryStreamRecord) {
		if (
			!confirm(
				`Remove this telemetry stream?\n\nDive-log values already filled from it are kept (their provenance still names the file).`
			)
		)
			return;
		busy = s.id;
		try {
			await api.deleteTelemetry(s.id);
			await refresh();
		} catch (e) {
			ui.error(e, 'Could not remove');
		} finally {
			busy = null;
		}
	}
</script>

<section class="panel">
	<div class="panel-header">
		<div>
			<h3>Telemetry</h3>
			<p class="muted small">
				Depth and temperature from a dive computer, GPS from the camera. Aligned to each
				video by clock, adjustable in the workstation.
			</p>
		</div>
		<button class="btn" onclick={importFile} disabled={busy !== null}>
			{#if busy === 'import'}<span class="spinner"></span>{:else}<Icon name="import" />{/if}
			Import FIT / UDDF / CSV
		</button>
	</div>

	{#if loading}
		<div class="panel-body"><span class="spinner"></span></div>
	{:else}
		{#if gpmfCandidates.length > 0}
			<div class="gpmf">
				<Icon name="gps" />
				<span class="grow small">
					{gpmfCandidates.length === 1
						? 'A clip has'
						: `${gpmfCandidates.length} clips have`} GoPro telemetry that has not been extracted
					yet.
				</span>
				{#each gpmfCandidates.slice(0, 3) as m (m.id)}
					<button class="btn btn-sm" onclick={() => extract(m)} disabled={busy !== null}>
						{#if busy === m.id}<span class="spinner"></span>{/if}{m.file_name}
					</button>
				{/each}
			</div>
		{/if}

		{#if streams.length === 0}
			<EmptyState
				icon="depth"
				title="No telemetry yet"
				description="Import your dive computer's FIT, UDDF or CSV export to get the depth profile, bottom time and temperature. GoPro GPS is extracted automatically when present."
				compact
			/>
		{:else}
			<ul class="streams">
				{#each streams as s (s.id)}
					<li>
						<div class="row">
							<span
								class="badge {s.source === 'GPMF' ? 'badge-teal' : 'badge-accent'}"
								>{TELEMETRY_SOURCE_LABELS[s.source]}</span
							>
							<span class="title truncate grow">
								{s.device_make || s.device_model
									? `${s.device_make ?? ''} ${s.device_model ?? ''}`.trim()
									: (s.file_name ?? 'Stream')}
								{#if s.file_name && (s.device_make || s.device_model)}<span
										class="faint"
									>
										· {s.file_name}</span
									>{/if}
							</span>
							<button
								class="btn btn-sm"
								onclick={() => apply(s, false)}
								disabled={busy !== null}
								title="Fill empty dive-log fields">Fill log</button
							>
							<button
								class="btn btn-sm"
								onclick={() => apply(s, true)}
								disabled={busy !== null}
								title="Overwrite dive-log fields with these values"
								>Overwrite log</button
							>
							<button
								class="btn btn-sm btn-ghost btn-danger"
								onclick={() => remove(s)}
								disabled={busy !== null}
								aria-label="Remove stream"><Icon name="trash" size={12} /></button
							>
						</div>
						<div class="facts small muted">
							<span>{s.sample_count} samples</span>
							{#if s.started_at}<span
									>starts {new Date(s.started_at).toLocaleString()}</span
								>{/if}
							{#if s.duration_s != null}<span>{formatTimecode(s.duration_s)}</span
								>{/if}
							{#if s.max_depth_m != null}<span>max {s.max_depth_m.toFixed(1)} m</span
								>{/if}
							{#if s.avg_depth_m != null}<span>avg {s.avg_depth_m.toFixed(1)} m</span
								>{/if}
							{#if s.min_temp_c != null}<span
									>{s.min_temp_c.toFixed(1)}–{(
										s.max_temp_c ?? s.min_temp_c
									).toFixed(1)} °C</span
								>{/if}
							{#if s.has_gps}<span
									>GPS {s.surface_latitude?.toFixed(4)}, {s.surface_longitude?.toFixed(
										4
									)}</span
								>{/if}
							{#if !s.has_depth}<span class="warn">no depth</span>{/if}
							{#if !s.has_temperature}<span class="warn">no temperature</span>{/if}
						</div>
						{#if s.warnings.length}
							<p class="small warn">{s.warnings.join(' ')}</p>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	{/if}
</section>

<style>
	.small {
		font-size: var(--text-xs);
	}
	.gpmf {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-4);
		background: var(--teal-soft);
		color: var(--teal);
		border-bottom: 1px solid var(--border);
		flex-wrap: wrap;
	}
	.streams {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.streams li {
		padding: var(--space-3) var(--space-4);
		border-bottom: 1px solid var(--border);
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	.streams li:last-child {
		border-bottom: none;
	}
	.title {
		font-size: var(--text-sm);
		font-weight: 500;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-3);
	}
	.warn {
		color: var(--warning);
	}
</style>
