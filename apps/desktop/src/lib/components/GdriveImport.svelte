<script lang="ts">
	import { formatBytes } from '@reefchronicle/shared-types';
	import { call } from '$lib/api/client';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';

	interface DriveFile {
		id: string;
		name: string;
		mimeType: string;
		size: number | null;
		modifiedTime: string | null;
	}
	interface DriveStatus {
		configured: boolean;
		connected: boolean;
		message: string | null;
	}

	let { diveId, onqueued }: { diveId: string | null; onqueued?: (count: number) => void } =
		$props();

	let status = $state<DriveStatus | null>(null);
	let files = $state<DriveFile[]>([]);
	let picked = $state<Record<string, boolean>>({});
	let query = $state('');
	let busy = $state<string | null>(null);
	let expanded = $state(false);

	async function load() {
		status = await call<DriveStatus>('gdrive_status');
	}
	$effect(() => {
		if (expanded && !status) void load();
	});

	async function connect() {
		busy = 'connect';
		try {
			status = await call<DriveStatus>('gdrive_connect');
			await search();
		} catch (e) {
			ui.error(e, 'Could not connect Google Drive');
		} finally {
			busy = null;
		}
	}

	async function search() {
		busy = 'list';
		try {
			files = await call<DriveFile[]>('gdrive_list', { folderId: null, name: query || null });
		} catch (e) {
			ui.error(e, 'Could not list Drive videos');
		} finally {
			busy = null;
		}
	}

	async function queue() {
		const chosen = files.filter((f) => picked[f.id]);
		if (!chosen.length) return;
		busy = 'import';
		try {
			const ids = await call<string[]>('gdrive_import', { files: chosen, diveId });
			ui.toast(
				'info',
				`Downloading ${ids.length} video${ids.length === 1 ? '' : 's'} from Google Drive`,
				'Files are saved to this computer first, then imported and processed locally.'
			);
			picked = {};
			onqueued?.(ids.length);
		} catch (e) {
			ui.error(e, 'Could not start download');
		} finally {
			busy = null;
		}
	}
</script>

<div class="drive">
	<button class="btn btn-ghost btn-sm" onclick={() => (expanded = !expanded)}>
		<Icon name={expanded ? 'chevron-down' : 'chevron-right'} size={12} /> Import from Google Drive
	</button>
	{#if expanded}
		<div class="body">
			{#if !status}
				<span class="spinner"></span>
			{:else if !status.configured}
				<p class="small muted">{status.message}</p>
			{:else if !status.connected}
				<button class="btn btn-sm" onclick={connect} disabled={busy !== null}>
					{#if busy === 'connect'}<span class="spinner"></span> Waiting for the browser…{:else}Connect
						Google Drive (read-only){/if}
				</button>
			{:else}
				<form
					class="row"
					onsubmit={(e) => {
						e.preventDefault();
						void search();
					}}
				>
					<input
						class="input grow"
						placeholder="Name contains… (empty = recent videos)"
						bind:value={query}
					/>
					<button class="btn btn-sm" type="submit" disabled={busy !== null}>Search</button
					>
				</form>
				{#if files.length}
					<ul class="files">
						{#each files as f (f.id)}
							<li>
								<label class="row">
									<input type="checkbox" bind:checked={picked[f.id]} />
									<span class="grow truncate">{f.name}</span>
									<span class="muted small">{formatBytes(f.size)}</span>
								</label>
							</li>
						{/each}
					</ul>
					<button
						class="btn btn-sm btn-primary"
						onclick={queue}
						disabled={busy !== null || !Object.values(picked).some(Boolean)}
					>
						<Icon name="import" size={12} /> Download and import selected
					</button>
				{:else if busy === 'list'}
					<span class="spinner"></span>
				{/if}
			{/if}
		</div>
	{/if}
</div>

<style>
	.body {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: var(--space-2) 0 0 var(--space-4);
	}
	.small {
		font-size: var(--text-xs);
	}
	.files {
		list-style: none;
		margin: 0;
		padding: 0;
		max-height: 12rem;
		overflow: auto;
		font-size: var(--text-sm);
	}
	.files li {
		padding: 0.2rem 0;
	}
</style>
