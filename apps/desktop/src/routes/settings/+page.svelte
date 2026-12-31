<script lang="ts">
	import { onMount } from 'svelte';
	import { revealItemInDir } from '@tauri-apps/plugin-opener';
	import type { LibraryInfo } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import WorkerPanel from '$lib/components/WorkerPanel.svelte';
	import { libraryInfo, relocateFfmpeg } from '$lib/api/library';
	import { ui, type Theme } from '$lib/state/ui.svelte';

	let info = $state<LibraryInfo | null>(null);
	let infoError = $state<string | null>(null);
	let relocating = $state(false);

	async function load() {
		try {
			info = await libraryInfo();
			infoError = null;
		} catch (e) {
			infoError = e instanceof Error ? e.message : String(e);
		}
	}
	onMount(load);

	async function relocate() {
		relocating = true;
		try {
			const status = await relocateFfmpeg();
			await load();
			ui.toast(
				status.available ? 'success' : 'warning',
				status.available
					? `FFmpeg ${status.version ?? ''} found`
					: 'FFmpeg still not found',
				status.error ?? undefined
			);
		} finally {
			relocating = false;
		}
	}

	const themes: { value: Theme; label: string }[] = [
		{ value: 'system', label: 'Match system' },
		{ value: 'light', label: 'Light' },
		{ value: 'dark', label: 'Dark' }
	];
</script>

<TopBar crumbs={[{ label: 'Settings' }]} />

<div class="page scroll">
	<h1>Settings</h1>

	<section class="panel">
		<div class="panel-header"><h3>Appearance</h3></div>
		<div class="panel-body row">
			{#each themes as t (t.value)}
				<button
					class="btn"
					class:btn-primary={ui.theme === t.value}
					onclick={() => ui.setTheme(t.value)}>{t.label}</button
				>
			{/each}
		</div>
	</section>

	<section class="panel">
		<div class="panel-header">
			<h3>Video tools (FFmpeg)</h3>
			<button class="btn btn-sm" onclick={relocate} disabled={relocating}>
				{#if relocating}<span class="spinner"></span>{:else}<Icon
						name="refresh"
						size={12}
					/>{/if} Detect again
			</button>
		</div>
		<div class="panel-body">
			{#if info?.ffmpeg.available}
				<dl class="kv">
					<dt>Status</dt>
					<dd><span class="badge badge-success">available</span></dd>
					<dt>Version</dt>
					<dd>{info.ffmpeg.version}</dd>
					<dt>ffmpeg</dt>
					<dd class="mono selectable">{info.ffmpeg.ffmpeg_path}</dd>
					<dt>ffprobe</dt>
					<dd class="mono selectable">{info.ffmpeg.ffprobe_path}</dd>
					<dt>Proxy encoder</dt>
					<dd>
						{info.ffmpeg.hw_encoder
							? `${info.ffmpeg.hw_encoder} (hardware)`
							: 'libx264 (software)'}
					</dd>
				</dl>
			{:else if info}
				<p class="danger">{info.ffmpeg.error ?? 'FFmpeg was not found.'}</p>
				<p class="muted small">
					Install FFmpeg (macOS: <code>brew install ffmpeg</code>; Windows/Linux: see
					ffmpeg.org) or set
					<code>REEFCHRONICLE_FFMPEG</code> / <code>REEFCHRONICLE_FFPROBE</code> to the binaries,
					then detect again.
				</p>
			{:else if infoError}
				<p class="danger">{infoError}</p>
			{:else}
				<span class="spinner"></span>
			{/if}
		</div>
	</section>

	<section class="panel">
		<div class="panel-header"><h3>Local AI worker</h3></div>
		<div class="panel-body"><WorkerPanel /></div>
	</section>

	<section class="panel">
		<div class="panel-header"><h3>Library</h3></div>
		<div class="panel-body">
			{#if info}
				<dl class="kv">
					<dt>Location</dt>
					<dd class="row">
						<span class="mono selectable truncate">{info.root}</span>
						<button
							class="btn btn-ghost btn-icon"
							onclick={() => revealItemInDir(info!.db_path)}
							title="Reveal"
							aria-label="Reveal library folder"
							><Icon name="reveal" size={14} /></button
						>
					</dd>
					<dt>Dives</dt>
					<dd>{info.dive_count}</dd>
					<dt>Media files</dt>
					<dd>{info.media_count}</dd>
					<dt>Schema</dt>
					<dd class="mono">{info.migrations.join(', ')}</dd>
				</dl>
				<p class="muted small">
					Set <code>REEFCHRONICLE_LIBRARY_DIR</code> before launching to use a different folder
					(for example an external SSD). Original videos are referenced in place and never copied
					here.
				</p>
			{/if}
		</div>
	</section>
</div>

<style>
	.page {
		flex: 1;
		/* Limits the text width while the scrollbar stays at the window edge. */
		padding: var(--space-5) max(var(--space-6), 100% - 60rem) var(--space-5) var(--space-6);
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
	.small {
		font-size: var(--text-sm);
		margin-top: var(--space-2);
	}
	.danger {
		color: var(--coral-ink);
	}
	code {
		font-family: var(--font-mono);
		font-size: 0.85em;
		background: var(--bg-sunken);
		padding: 0 0.3rem;
		border-radius: var(--radius-sm);
	}
</style>
