<script lang="ts">
	import { onMount } from 'svelte';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import * as api from '$lib/api/sync';
	import type { SyncConflict, SyncStatus } from '$lib/api/sync';
	import { library } from '$lib/state/library.svelte';
	import { ui } from '$lib/state/ui.svelte';

	let status = $state<SyncStatus | null>(null);
	let conflicts = $state<SyncConflict[]>([]);
	let preview = $state<{ counts: Record<string, number>; skipped: string[] } | null>(null);
	let busy = $state<string | null>(null);
	let apiUrl = $state('');
	let persona = $state('dev-diver');

	async function refresh() {
		try {
			[status, conflicts, preview] = await Promise.all([
				api.syncStatus(),
				api.syncConflicts(),
				api.syncPreview()
			]);
			apiUrl = status.config.api_url;
		} catch (e) {
			ui.error(e, 'Could not load sync status');
		}
	}
	onMount(refresh);

	async function act<T>(name: string, fn: () => Promise<T>, ok?: (r: T) => void) {
		busy = name;
		try {
			const r = await fn();
			ok?.(r);
			await refresh();
		} catch (e) {
			ui.error(e, `${name} failed`);
		} finally {
			busy = null;
		}
	}

	const isDev = $derived(status?.config.issuer.includes('/dev/oidc') ?? false);
	const selected = $derived(new Set(status?.selected_dives ?? []));

	async function toggle(diveId: string, on: boolean) {
		await act('Selection', () => api.syncSelectDive(diveId, on));
	}

	function summary(p: Record<string, unknown> | null) {
		if (!p) return '—';
		const keys = [
			'site_name',
			'display_name',
			'file_name',
			'category',
			'notes',
			'verification_state',
			'version'
		];
		return keys
			.filter((k) => p[k] != null && p[k] !== '')
			.map((k) => `${k}: ${String(p[k])}`)
			.join(' · ');
	}
	const labels: Record<string, string> = {
		dive: 'Dives',
		media_asset: 'Media records (metadata only)',
		telemetry_stream: 'Telemetry (depth/temperature, 0.5 Hz)',
		encounter: 'Encounters',
		video_track: 'Video tracks',
		taxonomic_identification: 'Identifications',
		review: 'Reviews'
	};
</script>

<TopBar crumbs={[{ label: 'Sync & sharing' }]}>
	{#snippet actions()}
		<button
			class="btn btn-primary"
			onclick={() =>
				act('Sync', api.syncNow, (r) =>
					ui.toast(
						r.rejected || r.errors.length ? 'warning' : 'success',
						`Synced: ${r.applied} sent, ${r.pulled} received${r.merged ? `, ${r.merged} merged` : ''}`,
						[
							r.conflicts ? `${r.conflicts} conflicts need a decision` : null,
							r.rejected ? `${r.rejected} rejected` : null,
							r.thumbnails_uploaded
								? `${r.thumbnails_uploaded} thumbnails uploaded`
								: null,
							...r.skipped
						]
							.filter(Boolean)
							.join(' · ') || undefined
					)
				)}
			disabled={!status?.signed_in || busy !== null}
		>
			{#if busy === 'Sync'}<span class="spinner"></span>{:else}<Icon name="refresh" />{/if} Sync
			now
		</button>
	{/snippet}
</TopBar>

<div class="page scroll">
	<h1>Sync & sharing</h1>
	<p class="muted">
		ReefChronicle works fully offline. Only the dives you select below are shared, and only
		their metadata and analysis results. <strong>Original videos never upload.</strong> A thumbnail
		is shared only for clips where you allowed it.
	</p>

	{#if !status}
		<div class="center"><span class="spinner"></span></div>
	{:else}
		<section class="panel">
			<div class="panel-header">
				<h3>Account</h3>
				{#if status.signed_in}<span class="badge badge-success">signed in</span>{:else}<span
						class="badge">offline</span
					>{/if}
			</div>
			<div class="panel-body stack">
				<div class="row">
					<div class="field grow">
						<label for="api">Server</label>
						<input id="api" class="input" bind:value={apiUrl} />
					</div>
					<button
						class="btn"
						onclick={() => act('Save server', () => api.syncSetConfig(apiUrl))}
						disabled={busy !== null}>Save</button
					>
				</div>
				<p class="faint tiny">
					Sign-in uses OAuth2/OIDC with PKCE at {status.config.issuer}. Tokens stay in the
					local library and never reach this window.
				</p>
				{#if status.signed_in}
					<div class="row">
						<span class="grow"
							>Signed in as <strong
								>{status.user?.display_name ??
									status.user?.email ??
									'unknown user'}</strong
							></span
						>
						<button class="btn" onclick={() => act('Sign out', api.syncLogout)}
							>Sign out</button
						>
					</div>
				{:else}
					<div class="row">
						{#if isDev}
							<label class="row small"
								>Dev persona
								<select class="select" bind:value={persona}>
									<option value="dev-diver">dev-diver</option>
									<option value="dev-diver-2">dev-diver-2</option>
									<option value="dev-org-admin">dev-org-admin</option>
									<option value="dev-researcher">dev-researcher</option>
									<option value="dev-reviewer">dev-reviewer</option>
								</select>
							</label>
						{/if}
						<button
							class="btn btn-primary"
							onclick={() =>
								act('Sign in', () => api.syncLogin(isDev ? persona : undefined))}
							disabled={busy !== null}
						>
							{#if busy === 'Sign in'}<span class="spinner"></span> Waiting for the browser…{:else}Sign
								in{/if}
						</button>
					</div>
				{/if}
			</div>
		</section>

		<section class="panel">
			<div class="panel-header">
				<h3>Dives to share</h3>
				<span class="muted small">{selected.size} selected</span>
			</div>
			{#if library.dives.length === 0}
				<EmptyState icon="dive" title="No dives yet" compact />
			{:else}
				<ul class="dives">
					{#each library.dives as d (d.id)}
						<li class="row">
							<input
								type="checkbox"
								checked={selected.has(d.id)}
								onchange={(e) => toggle(d.id, e.currentTarget.checked)}
								disabled={busy !== null}
								aria-label="Share dive {d.dive_number}"
							/>
							<a class="grow truncate" href="/dives/{d.id}"
								>#{d.dive_number ?? '—'} · {d.site_name ?? 'Unnamed site'}</a
							>
							<span class="badge"
								>{d.visibility.toLowerCase().replaceAll('_', ' ')}</span
							>
							{#if !d.started_at}<span
									class="badge badge-warning"
									title="Set the date before sharing">no date</span
								>{/if}
						</li>
					{/each}
				</ul>
			{/if}
			{#if preview && Object.keys(preview.counts).length}
				<div class="panel-body preview">
					<h4>Would be shared</h4>
					<ul class="plain small">
						{#each Object.entries(preview.counts) as [ty, n] (ty)}
							<li>{labels[ty] ?? ty}: {n}</li>
						{/each}
					</ul>
					<p class="faint tiny">
						Demonstration (mock) analysis results are never shared. Visibility is the
						more private of the dive's and the record's setting.
					</p>
				</div>
			{/if}
			{#if preview?.skipped.length}
				<div class="panel-body">
					<p class="warn small">{preview.skipped.join(' · ')}</p>
				</div>
			{/if}
		</section>

		<section class="panel">
			<div class="panel-header"><h3>Queue</h3></div>
			<div class="panel-body stack">
				<dl class="kv">
					<dt>Pending changes</dt>
					<dd>{status.pending}</dd>
					<dt>Synced records</dt>
					<dd>{status.synced_records}</dd>
					<dt>Server cursor</dt>
					<dd class="mono">{status.cursor}</dd>
					<dt>Last sync</dt>
					<dd>
						{status.last_report?.finished_at
							? new Date(status.last_report.finished_at).toLocaleString()
							: 'never'}
					</dd>
				</dl>
				{#if status.failed.length}
					<h4>Rejected by the server</h4>
					<ul class="plain small">
						{#each status.failed as f (f.id)}
							<li>
								<span class="badge badge-coral">{f.entity_type}</span>
								<span class="mono faint">{f.entity_id.slice(0, 8)}</span>
								{f.last_error}
							</li>
						{/each}
					</ul>
					<button class="btn btn-sm" onclick={() => act('Retry', api.syncRetryFailed)}
						>Retry rejected</button
					>
				{/if}
			</div>
		</section>

		<section class="panel">
			<div class="panel-header">
				<h3>Conflicts</h3>
				<span class="badge {conflicts.length ? 'badge-warning' : ''}"
					>{conflicts.length}</span
				>
			</div>
			{#if conflicts.length === 0}
				<EmptyState
					icon="check"
					title="No conflicts"
					description="When the same record changed here and on the server, you decide which version wins. Nothing is overwritten automatically."
					compact
				/>
			{:else}
				<ul class="conflicts">
					{#each conflicts as c (c.id)}
						<li class="stack">
							<div class="row">
								<span class="badge badge-warning">{c.entity_type}</span><span
									class="mono faint">{c.entity_id.slice(0, 8)}</span
								><span class="grow"></span><span class="faint tiny"
									>{new Date(c.detected_at).toLocaleString()}</span
								>
							</div>
							<div class="compare">
								<div>
									<h4>This computer</h4>
									<p class="small">{summary(c.local_payload)}</p>
								</div>
								<div>
									<h4>Server (v{c.remote_version ?? '?'})</h4>
									<p class="small">{summary(c.remote_payload)}</p>
								</div>
							</div>
							<div class="row">
								<button
									class="btn btn-sm"
									onclick={() =>
										act('Resolve', () =>
											api.syncResolveConflict(c.id, 'KEEP_LOCAL')
										)}>Keep mine</button
								>
								<button
									class="btn btn-sm"
									onclick={() =>
										act('Resolve', () =>
											api.syncResolveConflict(c.id, 'KEEP_REMOTE')
										)}>Keep server version</button
								>
							</div>
						</li>
					{/each}
				</ul>
			{/if}
		</section>
	{/if}
</div>

<style>
	.page {
		flex: 1;
		/* Limits the text width while the scrollbar stays at the window edge. */
		padding: var(--space-5) max(var(--space-6), 100% - 64rem) var(--space-5) var(--space-6);
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
	.small {
		font-size: var(--text-sm);
	}
	.tiny {
		font-size: var(--text-xs);
	}
	.warn {
		color: var(--warning);
	}
	.dives,
	.conflicts,
	.plain {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.dives li {
		padding: var(--space-2) var(--space-4);
		border-bottom: 1px solid var(--border);
	}
	.conflicts li {
		padding: var(--space-3) var(--space-4);
		border-bottom: 1px solid var(--border);
	}
	.compare {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--space-3);
	}
	.compare > div {
		padding: var(--space-2);
		background: var(--bg-sunken);
		border-radius: var(--radius-md);
		overflow-wrap: anywhere;
	}
	.select {
		width: auto;
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
