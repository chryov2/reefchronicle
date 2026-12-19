<script lang="ts">
	import { open } from '@tauri-apps/plugin-dialog';
	import { revealItemInDir } from '@tauri-apps/plugin-opener';
	import type { MediaAsset, ProvenanceEvent } from '@reefchronicle/shared-types';
	import {
		VISIBILITY_LABELS,
		formatBytes,
		formatFps,
		formatTimecode
	} from '@reefchronicle/shared-types';
	import * as api from '$lib/api/library';
	import { library } from '$lib/state/library.svelte';
	import { jobs, stageLabel } from '$lib/state/jobs.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';

	let { asset, onremoved }: { asset: MediaAsset; onremoved?: () => void } = $props();

	let provenance = $state<ProvenanceEvent[]>([]);
	let showProvenance = $state(false);
	let busy = $state(false);

	const job = $derived(jobs.activeForSubject('MEDIA', asset.id));
	const lastJob = $derived(jobs.forSubject('MEDIA', asset.id));
	const dive = $derived(asset.dive_id ? library.dive(asset.dive_id) : undefined);
	const duplicate = $derived(asset.duplicate_of ? library.media[asset.duplicate_of] : undefined);

	$effect(() => {
		if (!showProvenance) return;
		api.mediaProvenance(asset.id)
			.then((rows) => (provenance = rows))
			.catch(() => {});
	});

	async function relink() {
		const picked = await open({ multiple: false, title: 'Locate the original file' });
		if (!picked || Array.isArray(picked)) return;
		busy = true;
		try {
			const r = await api.relinkMedia(asset.id, picked);
			library.upsertMedia(r.asset);
			ui.toast(
				r.size_matches ? 'success' : 'warning',
				r.size_matches ? 'File relinked' : 'File relinked, size differs',
				r.size_matches
					? 'The fingerprint will be re-verified in the background.'
					: 'The chosen file has a different size. Its fingerprint will be recomputed; check that it is the same recording.'
			);
		} catch (e) {
			ui.error(e, 'Could not relink');
		} finally {
			busy = false;
		}
	}

	async function regenerate() {
		busy = true;
		try {
			await api.regenerateMedia(asset.id, true);
			ui.toast('info', 'Reprocessing queued');
		} catch (e) {
			ui.error(e, 'Could not queue reprocessing');
		} finally {
			busy = false;
		}
	}

	async function remove() {
		if (
			!confirm(
				`Remove "${asset.file_name}" from the library?\n\nThe original file stays on disk. Thumbnails and the proxy are deleted.`
			)
		)
			return;
		busy = true;
		try {
			await api.removeMedia(asset.id);
			library.removeMediaLocal(asset.id);
			await library.refreshDives();
			ui.toast('success', 'Removed from library', 'The original file was not touched.');
			onremoved?.();
		} catch (e) {
			ui.error(e, 'Could not remove');
		} finally {
			busy = false;
		}
	}

	async function keepDuplicate() {
		busy = true;
		try {
			library.upsertMedia(await api.keepDuplicateMedia(asset.id));
		} catch (e) {
			ui.error(e, 'Could not keep duplicate');
		} finally {
			busy = false;
		}
	}

	async function assign(e: Event) {
		const v = (e.currentTarget as HTMLSelectElement).value || null;
		try {
			library.upsertMedia(await api.assignMediaDive(asset.id, v));
			await library.refreshDives();
		} catch (err) {
			ui.error(err, 'Could not assign dive');
		}
	}

	async function setShare(key: 'share_thumbnail' | 'share_clips', value: boolean) {
		try {
			library.upsertMedia(await api.setMediaSharing(asset.id, { [key]: value }));
		} catch (err) {
			ui.error(err, 'Could not update sharing');
		}
	}

	async function reveal() {
		try {
			await revealItemInDir(asset.original_path);
		} catch (e) {
			ui.error(e, 'Could not reveal file');
		}
	}

	const fps = $derived(formatFps(asset.fps_num, asset.fps_den));
</script>

<div class="inspector stack">
	{#if asset.file_status === 'MISSING'}
		<div class="callout danger">
			<Icon name="warning" />
			<div class="grow">
				<strong>Original file not found.</strong>
				<p class="small">
					Reconnect the drive or locate the file to resume playback and processing.
				</p>
			</div>
			<button class="btn btn-sm" onclick={relink} disabled={busy}
				><Icon name="link" size={12} /> Locate…</button
			>
		</div>
	{/if}

	{#if asset.import_status === 'DUPLICATE'}
		<div class="callout warning">
			<Icon name="copy" />
			<div class="grow">
				<strong>Duplicate content.</strong>
				<p class="small">
					Same SHA-256 fingerprint as
					{#if duplicate}<a href="/media/{duplicate.id}">{duplicate.file_name}</a
						>{:else}another library file{/if}. No proxy was generated.
				</p>
			</div>
			<div class="stack-sm">
				<button class="btn btn-sm" onclick={keepDuplicate} disabled={busy}
					>Keep anyway</button
				>
				<button class="btn btn-sm btn-danger" onclick={remove} disabled={busy}
					>Remove</button
				>
			</div>
		</div>
	{/if}

	{#if job}
		<div class="callout info">
			<span class="spinner"></span>
			<div class="grow">
				<strong>{stageLabel(job)}</strong>
				<div class="progress">
					<span style:width="{Math.round(job.progress * 100)}%"></span>
				</div>
			</div>
			<button class="btn btn-sm" onclick={() => jobs.cancel(job.id)}>Cancel</button>
		</div>
	{:else if lastJob?.status === 'FAILED'}
		<div class="callout danger">
			<Icon name="warning" />
			<div class="grow">
				<strong>Processing failed</strong>
				<p class="small selectable">{lastJob.error}</p>
			</div>
			<button class="btn btn-sm" onclick={() => jobs.retry(lastJob.id)}
				><Icon name="refresh" size={12} /> Retry</button
			>
		</div>
	{/if}

	<section>
		<h4>Dive</h4>
		<select class="select" value={asset.dive_id ?? ''} onchange={assign}>
			<option value="">Unassigned</option>
			{#each library.dives as d (d.id)}
				<option value={d.id}
					>#{d.dive_number ?? '—'} · {d.site_name ?? 'Unnamed site'}</option
				>
			{/each}
		</select>
		{#if dive}<a class="small" href="/dives/{dive.id}">Open dive →</a>{/if}
	</section>

	<section>
		<h4>Recording</h4>
		<dl class="kv">
			<dt>File</dt>
			<dd class="selectable">{asset.file_name}</dd>
			<dt>Size</dt>
			<dd>{formatBytes(asset.file_size_bytes)}</dd>
			{#if asset.duration_s != null}<dt>Duration</dt>
				<dd>{formatTimecode(asset.duration_s, true)}</dd>{/if}
			{#if asset.width}<dt>Resolution</dt>
				<dd>{asset.width}×{asset.height}{fps ? ` @ ${fps} fps` : ''}</dd>{/if}
			{#if asset.video_codec}<dt>Codec</dt>
				<dd>
					{asset.video_codec}{asset.audio_codec ? ` + ${asset.audio_codec}` : ''}
				</dd>{/if}
			<dt>Recorded</dt>
			<dd>{asset.recorded_at ? new Date(asset.recorded_at).toLocaleString() : 'Unknown'}</dd>
			<dt>Camera</dt>
			<dd>
				{asset.camera_make
					? `${asset.camera_make}${asset.camera_model ? ` ${asset.camera_model}` : ''}`
					: 'Unknown'}
			</dd>
			<dt>GPS in file</dt>
			<dd>
				{#if asset.gps_latitude != null}
					{asset.gps_latitude.toFixed(5)}, {asset.gps_longitude?.toFixed(5)}
				{:else if asset.has_gpmf}
					GoPro telemetry stream present
				{:else}
					None
				{/if}
			</dd>
			<dt>Fingerprint</dt>
			<dd class="mono selectable truncate" title={asset.sha256 ?? ''}>
				{asset.sha256 ? asset.sha256.slice(0, 16) + '…' : 'computing…'}
			</dd>
			<dt>Proxy</dt>
			<dd>{asset.proxy_status.toLowerCase()}</dd>
		</dl>
	</section>

	<section>
		<h4>Location on disk</h4>
		<p class="path mono selectable">{asset.original_path}</p>
		<div class="row wrap">
			<button class="btn btn-sm" onclick={reveal}
				><Icon name="reveal" size={12} /> Reveal</button
			>
			<button class="btn btn-sm" onclick={relink} disabled={busy}
				><Icon name="link" size={12} /> Relink…</button
			>
			<button class="btn btn-sm" onclick={regenerate} disabled={busy || !!job}
				><Icon name="refresh" size={12} /> Reprocess</button
			>
			<button class="btn btn-sm btn-danger" onclick={remove} disabled={busy}
				><Icon name="trash" size={12} /> Remove</button
			>
		</div>
	</section>

	<section>
		<h4>Sharing</h4>
		<p class="small muted">
			Visibility: {VISIBILITY_LABELS[asset.visibility]}. The original video is never uploaded
			automatically.
		</p>
		<label class="row small"
			><input
				type="checkbox"
				checked={asset.share_thumbnail}
				onchange={(e) => setShare('share_thumbnail', e.currentTarget.checked)}
			/> Allow thumbnail to sync</label
		>
		<label class="row small"
			><input
				type="checkbox"
				checked={asset.share_clips}
				onchange={(e) => setShare('share_clips', e.currentTarget.checked)}
			/> Allow short clips to sync</label
		>
	</section>

	<section>
		<button class="btn btn-ghost btn-sm" onclick={() => (showProvenance = !showProvenance)}>
			<Icon name={showProvenance ? 'chevron-down' : 'chevron-right'} size={12} /> History ({showProvenance
				? provenance.length
				: '…'})
		</button>
		{#if showProvenance}
			<ul class="history">
				{#each provenance as e (e.id)}
					<li>
						<span class="mono faint">{new Date(e.created_at).toLocaleString()}</span>
						<span class="badge">{e.actor_type.toLowerCase()}</span>
						<span>{e.event_type.toLowerCase().replaceAll('_', ' ')}</span>
					</li>
				{:else}
					<li class="faint">No events</li>
				{/each}
			</ul>
		{/if}
	</section>
</div>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.callout {
		display: flex;
		gap: var(--space-3);
		align-items: flex-start;
		padding: var(--space-3);
		border-radius: var(--radius-md);
		border: 1px solid var(--border);
		font-size: var(--text-sm);
		background: var(--bg-sunken);
	}
	.callout.danger {
		border-color: var(--danger);
		background: var(--coral-soft);
	}
	.callout.warning {
		border-color: var(--warning);
		background: rgba(228, 162, 27, 0.12);
	}
	.callout.info {
		border-color: var(--accent);
		background: var(--accent-soft);
	}
	.callout .progress {
		margin-top: var(--space-2);
	}
	.stack-sm {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	.small {
		font-size: var(--text-sm);
	}
	.path {
		font-size: var(--text-xs);
		color: var(--text-muted);
		overflow-wrap: anywhere;
	}
	.wrap {
		flex-wrap: wrap;
	}
	.history {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.3rem;
		font-size: var(--text-xs);
	}
	.history li {
		display: flex;
		gap: var(--space-2);
		align-items: center;
	}
</style>
