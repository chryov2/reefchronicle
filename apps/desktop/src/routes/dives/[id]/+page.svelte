<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import TopBar from '$lib/components/TopBar.svelte';
	import DiveForm from '$lib/components/DiveForm.svelte';
	import TelemetryPanel from '$lib/components/TelemetryPanel.svelte';
	import ContributionOffer from '$lib/components/ContributionOffer.svelte';
	import {
		syncStatus,
		syncSelectDive,
		syncDiveOrg,
		syncSetDiveOrg,
		syncMemberships,
		type Membership
	} from '$lib/api/sync';
	import MediaCard from '$lib/components/MediaCard.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import ImportDialog from '$lib/components/ImportDialog.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { library } from '$lib/state/library.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import { formatTimecode } from '@reefchronicle/shared-types';

	const id = $derived(page.params.id ?? '');
	let importOpen = $state(false);
	let loadError = $state<string | null>(null);
	let loading = $state(true);
	let shared = $state(false);
	let shareOrg = $state<string>('');
	let memberships = $state<Membership[]>([]);

	$effect(() => {
		const current = id;
		syncStatus()
			.then((st) => {
				shared = st.selected_dives.includes(current);
				if (st.signed_in) {
					syncMemberships()
						.then((m) => (memberships = m))
						.catch(() => (memberships = []));
				}
			})
			.catch(() => {});
		syncDiveOrg(current)
			.then((o) => (shareOrg = o ?? ''))
			.catch(() => {});
	});

	async function changeShareOrg() {
		try {
			shareOrg = (await syncSetDiveOrg(id, shareOrg || null)) ?? '';
			const name = memberships.find((m) => m.org_id === shareOrg)?.org_name;
			ui.toast(
				'info',
				name ? `Shared with ${name} on next sync` : 'Not shared with an organization',
				name
					? 'Its reviewers can review the results at the dive’s visibility level.'
					: undefined
			);
		} catch (e) {
			ui.error(e, 'Could not change the organization');
		}
	}

	async function toggleShare() {
		try {
			const list = await syncSelectDive(id, !shared);
			shared = list.includes(id);
			ui.toast(
				'info',
				shared ? 'Dive will be shared on next sync' : 'Dive removed from sharing',
				shared
					? 'Metadata and analysis results only; original videos never upload.'
					: 'Unsent changes were dropped. Data already on the server stays until you delete it there.'
			);
		} catch (e) {
			ui.error(e, 'Could not change sharing');
		}
	}

	$effect(() => {
		const current = id;
		loading = true;
		loadError = null;
		Promise.all([library.loadDive(current), library.loadMediaForDive(current)])
			.catch((e) => (loadError = e instanceof Error ? e.message : String(e)))
			.finally(() => (loading = false));
	});

	const dive = $derived(library.dive(id));
	const media = $derived(library.mediaForDive(id));
	const totalFootage = $derived(media.reduce((n, m) => n + (m.duration_s ?? 0), 0));
	const title = $derived(
		dive
			? `Dive #${dive.dive_number ?? '—'}${dive.site_name ? ` · ${dive.site_name}` : ''}`
			: 'Dive'
	);

	async function remove() {
		if (!dive) return;
		if (
			!confirm(
				`Delete this dive log?\n\nMedia files stay in the library (unassigned). Original files are never deleted.`
			)
		)
			return;
		try {
			await library.deleteDive(dive.id);
			ui.toast('success', 'Dive deleted');
			await goto('/dives');
		} catch (e) {
			ui.error(e, 'Could not delete dive');
		}
	}
</script>

<TopBar crumbs={[{ label: 'Dives', href: '/dives' }, { label: title }]}>
	{#snippet actions()}
		{#if shared && memberships.length > 0}
			<select
				class="select"
				aria-label="Share with organization"
				title="Organization whose reviewers may review this dive"
				bind:value={shareOrg}
				onchange={changeShareOrg}
			>
				<option value="">No organization</option>
				{#each memberships as m (m.org_id)}<option value={m.org_id}>{m.org_name}</option
					>{/each}
			</select>
		{/if}
		<button
			class="btn"
			class:btn-primary={shared}
			onclick={toggleShare}
			title="Choose whether this dive syncs to the shared platform"
		>
			<Icon name="link" />
			{shared ? 'Shared' : 'Share'}
		</button>
		<button class="btn btn-primary" onclick={() => (importOpen = true)}
			><Icon name="import" /> Import footage</button
		>
		<button
			class="btn btn-ghost btn-icon btn-danger"
			onclick={remove}
			title="Delete dive"
			aria-label="Delete dive"><Icon name="trash" /></button
		>
	{/snippet}
</TopBar>

<div class="page scroll">
	{#if loading && !dive}
		<div class="center"><span class="spinner"></span></div>
	{:else if loadError || !dive}
		<EmptyState
			icon="warning"
			title="Dive not found"
			description={loadError ?? 'This dive may have been deleted.'}
		>
			<a class="btn" href="/dives">Back to library</a>
		</EmptyState>
	{:else}
		<ContributionOffer diveId={id} />

		<header class="head">
			<div>
				<h1>{title}</h1>
				<p class="muted">
					{dive.started_at ? new Date(dive.started_at).toLocaleString() : 'Date not set'}
					· {media.length} file{media.length === 1 ? '' : 's'}
					{#if totalFootage > 0}· {formatTimecode(totalFootage)} of footage{/if}
				</p>
			</div>
		</header>

		<section class="panel">
			<div class="panel-header">
				<h3>Footage</h3>
				<span class="muted small">Click a clip to open the workstation</span>
			</div>
			<div class="panel-body">
				{#if media.length === 0}
					<EmptyState
						icon="film"
						title="No footage yet"
						description="Import MP4/MOV files from a GoPro, phone or memory card. Files stay in place; a playback proxy is generated locally."
						compact
					>
						<button class="btn btn-primary" onclick={() => (importOpen = true)}
							><Icon name="import" /> Import footage</button
						>
					</EmptyState>
				{:else}
					<div class="grid">
						{#each media as m (m.id)}
							<MediaCard asset={m} />
						{/each}
					</div>
				{/if}
			</div>
		</section>

		<TelemetryPanel diveId={id} {media} />

		<section class="panel">
			<div class="panel-header">
				<h3>Dive log</h3>
				<span class="muted small">Each field remembers where its value came from</span>
			</div>
			<div class="panel-body">
				<DiveForm {dive} />
			</div>
		</section>
	{/if}
</div>

<ImportDialog bind:open={importOpen} diveId={id} />

<style>
	.page {
		flex: 1;
		padding: var(--space-5) var(--space-6);
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(13.75rem, 1fr));
		gap: var(--space-3);
	}
	.small {
		font-size: var(--text-xs);
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
