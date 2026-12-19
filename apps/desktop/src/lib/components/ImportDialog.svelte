<script lang="ts">
	import { open } from '@tauri-apps/plugin-dialog';
	import { SvelteSet } from 'svelte/reactivity';
	import type { ImportOutcome, ScannedFile } from '@reefchronicle/shared-types';
	import { formatBytes } from '@reefchronicle/shared-types';
	import { scanFolder } from '$lib/api/library';
	import { library } from '$lib/state/library.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';
	import GdriveImport from './GdriveImport.svelte';

	let {
		open: isOpen = $bindable(false),
		diveId = null,
		onimported
	}: {
		open?: boolean;
		diveId?: string | null;
		onimported?: (outcomes: ImportOutcome[]) => void;
	} = $props();

	// svelte-ignore state_referenced_locally
	let targetDive = $state<string | null>(diveId);
	let createNewDive = $state(false);
	let files = $state<ScannedFile[]>([]);
	let selected = new SvelteSet<string>();
	let scanning = $state(false);
	let importing = $state(false);
	let outcomes = $state<ImportOutcome[] | null>(null);
	let folderPath = $state<string | null>(null);

	$effect(() => {
		if (isOpen) {
			targetDive = diveId;
			createNewDive = diveId == null && library.dives.length === 0;
		}
	});

	const selectable = $derived(files.filter((f) => !f.already_imported));
	const selectedCount = $derived(selectable.filter((f) => selected.has(f.path)).length);
	const totalBytes = $derived(
		selectable.filter((f) => selected.has(f.path)).reduce((n, f) => n + f.size_bytes, 0)
	);

	async function pickFiles() {
		const picked = await open({
			multiple: true,
			title: 'Choose underwater video or photos',
			filters: [
				{
					name: 'Video',
					extensions: ['mp4', 'MP4', 'mov', 'MOV', 'm4v', 'mkv', 'avi', 'mts', '360']
				},
				{ name: 'Images', extensions: ['jpg', 'jpeg', 'png', 'heic', 'webp', 'dng', 'gpr'] }
			]
		});
		if (!picked) return;
		const paths = Array.isArray(picked) ? picked : [picked];
		folderPath = null;
		addFiles(
			paths.map((p) => ({
				path: p,
				file_name: p.split(/[\\/]/).pop() ?? p,
				size_bytes: 0,
				kind: /\.(jpe?g|png|heic|webp|dng|gpr)$/i.test(p) ? 'IMAGE' : 'VIDEO',
				already_imported: false
			}))
		);
	}

	async function pickFolder() {
		const picked = await open({ directory: true, title: 'Choose a folder or memory card' });
		if (!picked || Array.isArray(picked)) return;
		scanning = true;
		try {
			folderPath = picked;
			const found = await scanFolder(picked);
			files = [];
			selected.clear();
			addFiles(found);
			if (found.length === 0) ui.toast('info', 'No media files found', picked);
		} catch (e) {
			ui.error(e, 'Could not scan folder');
		} finally {
			scanning = false;
		}
	}

	function addFiles(items: ScannedFile[]) {
		const known = new Set(files.map((f) => f.path));
		const fresh = items.filter((f) => !known.has(f.path));
		files = [...files, ...fresh];
		for (const f of fresh) if (!f.already_imported) selected.add(f.path);
	}

	function toggle(path: string) {
		if (selected.has(path)) selected.delete(path);
		else selected.add(path);
	}

	function toggleAll() {
		if (selectedCount === selectable.length) selected.clear();
		else for (const f of selectable) selected.add(f.path);
	}

	async function runImport() {
		importing = true;
		try {
			let dive = targetDive;
			if (createNewDive) {
				const created = await library.createDive({});
				dive = created.id;
			}
			const paths = selectable.filter((f) => selected.has(f.path)).map((f) => f.path);
			const result = await library.importFiles(paths, dive);
			outcomes = result;
			const imported = result.filter((o) => o.status === 'imported').length;
			const errors = result.filter((o) => o.status === 'error');
			if (imported > 0) {
				ui.toast(
					'success',
					`${imported} file${imported === 1 ? '' : 's'} added to the library`,
					'Fingerprinting and proxy generation continue in the background.'
				);
			}
			if (errors.length > 0) {
				ui.toast(
					'error',
					`${errors.length} file${errors.length === 1 ? '' : 's'} failed`,
					errors[0]?.message ?? ''
				);
			}
			onimported?.(result);
			if (errors.length === 0) close();
		} catch (e) {
			ui.error(e, 'Import failed');
		} finally {
			importing = false;
		}
	}

	function close() {
		isOpen = false;
		files = [];
		selected.clear();
		outcomes = null;
		folderPath = null;
	}

	function onkeydown(e: KeyboardEvent) {
		if (e.key === 'Escape' && !importing) close();
	}
</script>

{#if isOpen}
	<div
		class="backdrop"
		role="presentation"
		onclick={(e) => e.target === e.currentTarget && !importing && close()}
		{onkeydown}
	>
		<div class="dialog panel" role="dialog" aria-modal="true" aria-labelledby="import-title">
			<div class="panel-header">
				<h3 id="import-title">Import footage</h3>
				<button
					class="btn btn-ghost btn-icon"
					onclick={close}
					disabled={importing}
					aria-label="Close"
				>
					<Icon name="x" />
				</button>
			</div>

			<div class="panel-body stack">
				<p class="muted small">
					Files stay where they are. ReefChronicle records a reference, fingerprints each
					file and builds a 720p playback proxy. Originals are never modified or copied.
				</p>

				<div class="row">
					<button class="btn" onclick={pickFiles} disabled={importing}>
						<Icon name="film" /> Choose files…
					</button>
					<button class="btn" onclick={pickFolder} disabled={importing || scanning}>
						{#if scanning}<span class="spinner"></span>{:else}<Icon
								name="folder"
							/>{/if}
						Scan folder or memory card…
					</button>
					{#if folderPath}<span class="muted small truncate grow" title={folderPath}
							>{folderPath}</span
						>{/if}
				</div>

				<GdriveImport diveId={targetDive} onqueued={() => close()} />

				{#if files.length > 0}
					<div class="list">
						<div class="list-head">
							<label class="row">
								<input
									type="checkbox"
									checked={selectedCount === selectable.length &&
										selectable.length > 0}
									indeterminate={selectedCount > 0 &&
										selectedCount < selectable.length}
									onchange={toggleAll}
								/>
								<span>{selectedCount} of {selectable.length} selected</span>
							</label>
							{#if totalBytes > 0}<span class="muted small"
									>{formatBytes(totalBytes)}</span
								>{/if}
						</div>
						<ul class="scroll">
							{#each files as f (f.path)}
								<li class:disabled={f.already_imported}>
									<label class="row">
										<input
											type="checkbox"
											checked={selected.has(f.path)}
											disabled={f.already_imported}
											onchange={() => toggle(f.path)}
										/>
										<Icon
											name={f.kind === 'VIDEO' ? 'film' : 'image'}
											size={14}
										/>
										<span class="truncate grow" title={f.path}
											>{f.file_name}</span
										>
										{#if f.already_imported}
											<span class="badge">Already in library</span>
										{:else if f.size_bytes > 0}
											<span class="muted small"
												>{formatBytes(f.size_bytes)}</span
											>
										{/if}
									</label>
								</li>
							{/each}
						</ul>
					</div>
				{/if}

				<div class="field">
					<label for="import-dive">Assign to dive</label>
					<div class="row">
						<select
							id="import-dive"
							class="select grow"
							bind:value={targetDive}
							disabled={createNewDive || importing}
						>
							<option value={null}>Unassigned (sort later)</option>
							{#each library.dives as d (d.id)}
								<option value={d.id}
									>#{d.dive_number ?? '—'} · {d.site_name ??
										'Unnamed site'}</option
								>
							{/each}
						</select>
						<label class="row small">
							<input
								type="checkbox"
								bind:checked={createNewDive}
								disabled={importing}
							/>
							New dive
						</label>
					</div>
				</div>

				{#if outcomes}
					<ul class="outcomes">
						{#each outcomes.filter((o) => o.status !== 'imported') as o (o.path)}
							<li class="small">
								<span
									class="badge {o.status === 'error'
										? 'badge-coral'
										: 'badge-warning'}">{o.status.replace('_', ' ')}</span
								>
								<span class="truncate">{o.path.split(/[\\/]/).pop()}</span>
								{#if o.message}<span class="muted">— {o.message}</span>{/if}
							</li>
						{/each}
					</ul>
				{/if}
			</div>

			<div class="footer">
				<button class="btn" onclick={close} disabled={importing}>Cancel</button>
				<button
					class="btn btn-primary"
					onclick={runImport}
					disabled={importing || selectedCount === 0}
				>
					{#if importing}<span class="spinner"></span>{:else}<Icon name="import" />{/if}
					Import {selectedCount > 0 ? selectedCount : ''}
				</button>
			</div>
		</div>
	</div>
{/if}

<style>
	.backdrop {
		position: fixed;
		inset: 0;
		background: var(--overlay);
		display: grid;
		place-items: center;
		z-index: 50;
	}
	.dialog {
		width: min(44rem, calc(100vw - 2rem));
		max-height: calc(100vh - 4rem);
		display: flex;
		flex-direction: column;
		box-shadow: var(--shadow-md);
	}
	.panel-body {
		overflow: auto;
	}
	.small {
		font-size: var(--text-sm);
	}
	.list {
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		overflow: hidden;
	}
	.list-head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		padding: var(--space-2) var(--space-3);
		background: var(--bg-sunken);
		font-size: var(--text-sm);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		max-height: 16rem;
	}
	li {
		padding: 0.3rem var(--space-3);
		border-top: 1px solid var(--border);
		font-size: var(--text-sm);
	}
	li.disabled {
		color: var(--text-faint);
	}
	li label {
		cursor: pointer;
	}
	.outcomes li {
		display: flex;
		gap: var(--space-2);
		align-items: center;
		border: none;
		padding: 0.2rem 0;
	}
	.footer {
		display: flex;
		justify-content: flex-end;
		gap: var(--space-2);
		padding: var(--space-3) var(--space-4);
		border-top: 1px solid var(--border);
	}
</style>
