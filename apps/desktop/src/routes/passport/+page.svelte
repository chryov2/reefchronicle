<script lang="ts">
	import { onMount } from 'svelte';
	import type { BucketItem, Passport, PassportEntry } from '@reefchronicle/shared-types';
	import { VERIFICATION_LABELS } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import BiologyPanel from '$lib/components/BiologyPanel.svelte';
	import * as api from '$lib/api/biology';
	import { fileUrl } from '$lib/api/library';
	import { needsName, sightingCount } from '$lib/passport';
	import { ui } from '$lib/state/ui.svelte';

	let passport = $state<Passport | null>(null);
	let bucket = $state<BucketItem[]>([]);
	let loading = $state(true);
	let onlyAdded = $state(false);
	let selected = $state<PassportEntry | null>(null);
	let newWish = $state('');
	let query = $state('');

	async function load() {
		loading = true;
		try {
			[passport, bucket] = await Promise.all([api.passport(onlyAdded), api.bucketList()]);
		} catch (e) {
			ui.error(e, 'Could not load passport');
		} finally {
			loading = false;
		}
	}
	onMount(load);
	$effect(() => {
		void onlyAdded;
		void load();
	});

	const entries = $derived(
		(passport?.entries ?? []).filter((e) => {
			const q = query.trim().toLowerCase();
			return (
				!q ||
				e.name.toLowerCase().includes(q) ||
				(e.common_name ?? '').toLowerCase().includes(q) ||
				e.category.toLowerCase().includes(q)
			);
		})
	);
	const reviewed = $derived(entries.filter((e) => !e.unverified_only));
	const proposals = $derived(entries.filter((e) => e.unverified_only && !needsName(e)));
	const unnamed = $derived(entries.filter(needsName));

	async function addWish() {
		if (!newWish.trim()) return;
		try {
			await api.bucketAdd(newWish);
			newWish = '';
			bucket = await api.bucketList();
		} catch (e) {
			ui.error(e, 'Could not add');
		}
	}
	async function achieve(item: BucketItem, entry?: PassportEntry) {
		bucket = await api.bucketAchieve(item.id, entry?.representative_encounter_id ?? null);
	}
	async function unachieve(item: BucketItem) {
		bucket = await api.bucketAchieve(item.id, null);
	}
	async function removeWish(item: BucketItem) {
		bucket = await api.bucketRemove(item.id);
	}
	/** A bucket-list item is "seen" when a reviewed passport entry matches its label. */
	function matchFor(item: BucketItem): PassportEntry | undefined {
		const l = item.label.toLowerCase();
		return reviewed.find(
			(e) => e.name.toLowerCase() === l || (e.common_name ?? '').toLowerCase() === l
		);
	}
	const fmtDate = (iso: string | null) => (iso ? new Date(iso).toLocaleDateString() : '—');
</script>

<TopBar crumbs={[{ label: 'Marine Life Passport' }]}>
	{#snippet actions()}
		<label class="row small">
			<input type="checkbox" bind:checked={onlyAdded} /> Only encounters I added
		</label>
	{/snippet}
</TopBar>

<div class="page">
	<div class="main scroll">
		<div class="toolbar">
			<div>
				<h1>Marine Life Passport</h1>
				{#if passport}
					<p class="muted">
						{passport.species_count} species and {passport.genus_or_higher_count} higher taxa
						confirmed, from {passport.encounter_count} sightings over {passport.dive_count}
						{passport.dive_count === 1 ? 'dive' : 'dives'}
						{#if passport.unverified_encounter_count > 0}
							· <a class="to-check" href="/sightings?view=check"
								>{passport.unverified_encounter_count} to check</a
							>
						{/if}
					</p>
				{/if}
			</div>
			<div class="search">
				<Icon name="search" size={14} />
				<input
					class="input"
					type="search"
					placeholder="Search species…"
					bind:value={query}
				/>
			</div>
		</div>

		{#if loading && !passport}
			<div class="center"><span class="spinner"></span></div>
		{:else if entries.length === 0}
			<EmptyState
				icon="passport"
				title="No sightings yet"
				description="Run the AI analysis on a dive video and confirm what you saw. Confirmed species appear here with every encounter you can revisit."
			>
				<a class="btn btn-primary" href="/dives">Go to dives</a>
			</EmptyState>
		{:else}
			{#if reviewed.length}
				<h2 class="section-title">Confirmed</h2>
				<div class="grid">
					{#each reviewed as e (e.representative_encounter_id)}
						{@render card(e)}
					{/each}
				</div>
			{/if}
			{#if proposals.length || unnamed.length}
				<div class="section-head">
					<h2 class="section-title">
						AI proposals, not yet reviewed
						<span class="badge badge-warning">unverified</span>
					</h2>
					<a class="btn btn-sm btn-primary" href="/sightings?view=check">
						<Icon name="check" size={12} /> Check sightings
					</a>
				</div>
				<p class="muted small">
					The local AI proposed these and nobody has confirmed them. They do not count
					towards your passport yet.
				</p>
			{/if}
			{#if proposals.length}
				<div class="grid">
					{#each proposals as e (e.representative_encounter_id)}
						{@render card(e)}
					{/each}
				</div>
			{/if}
			{#if unnamed.length}
				<section class="panel">
					<div class="panel-header">
						<h3>Needs a name</h3>
						<span class="muted small"
							>The AI could not tell the species, genus or family</span
						>
					</div>
					<ul class="unnamed">
						{#each unnamed as e (e.representative_encounter_id)}
							{@const thumb = fileUrl(e.thumbnail_path)}
							<li>
								<button
									class="unnamed-row"
									class:selected={selected?.representative_encounter_id ===
										e.representative_encounter_id}
									onclick={() => (selected = e)}
								>
									<span
										class="mini"
										style:background-image={thumb ? `url("${thumb}")` : null}
										>{#if !thumb}<Icon name="film" size={14} />{/if}</span
									>
									<span class="grow truncate">
										<span class="name">{e.name}</span>
										<span class="meta">{e.category}</span>
									</span>
									<span class="meta">{sightingCount(e.encounter_count)}</span>
								</button>
							</li>
						{/each}
					</ul>
				</section>
			{/if}
		{/if}

		<section class="panel bucket">
			<div class="panel-header">
				<h3>Bucket list</h3>
				<span class="muted small"
					>{bucket.filter((b) => b.achieved_at).length} / {bucket.length} seen</span
				>
			</div>
			<div class="panel-body stack">
				<form
					class="row"
					onsubmit={(e) => {
						e.preventDefault();
						void addWish();
					}}
				>
					<input
						class="input grow"
						placeholder="A species you hope to see, e.g. Manta birostris"
						bind:value={newWish}
					/>
					<button class="btn btn-primary" type="submit" disabled={!newWish.trim()}
						><Icon name="plus" /> Add</button
					>
				</form>
				{#if bucket.length === 0}
					<p class="muted small">Nothing on the list yet.</p>
				{:else}
					<ul class="wishes">
						{#each bucket as item (item.id)}
							{@const match = matchFor(item)}
							<li class="row" class:done={item.achieved_at}>
								<Icon name={item.achieved_at ? 'check' : 'search'} size={14} />
								<span class="grow">{item.label}</span>
								{#if item.achieved_at}
									<span class="muted small">seen {fmtDate(item.achieved_at)}</span
									>
									<button
										class="btn btn-sm btn-ghost"
										onclick={() => unachieve(item)}>Undo</button
									>
								{:else if match}
									<button
										class="btn btn-sm btn-primary"
										onclick={() => achieve(item, match)}
										>Mark seen ({match.encounter_count})</button
									>
								{:else}
									<button class="btn btn-sm" onclick={() => achieve(item)}
										>Mark seen</button
									>
								{/if}
								<button
									class="btn btn-sm btn-ghost btn-danger"
									onclick={() => removeWish(item)}
									aria-label="Remove"><Icon name="x" size={12} /></button
								>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</section>
	</div>

	<aside class="detail panel scroll">
		{#if selected}
			<div class="panel-header">
				<h3 class="truncate">{selected.name}</h3>
				<button
					class="btn btn-ghost btn-icon"
					onclick={() => (selected = null)}
					aria-label="Close"><Icon name="x" /></button
				>
			</div>
			<div class="panel-body stack">
				{#if selected.thumbnail_path}
					<img class="hero" src={fileUrl(selected.thumbnail_path)} alt={selected.name} />
				{/if}
				<dl class="kv">
					<dt>Status</dt>
					<dd>{VERIFICATION_LABELS[selected.best_state]}</dd>
					<dt>First seen</dt>
					<dd>{fmtDate(selected.first_seen_at)}</dd>
					<dt>Most recent</dt>
					<dd>{fmtDate(selected.last_seen_at)}</dd>
					<dt>Encounters</dt>
					<dd>
						{selected.encounter_count} across {selected.dive_count} dive{selected.dive_count ===
						1
							? ''
							: 's'}
						{#if !selected.unverified_only && selected.unverified_encounter_count > 0}
							<br /><span class="muted"
								>+{selected.unverified_encounter_count} to check, not counted</span
							>
						{/if}
					</dd>
					<dt>Locations</dt>
					<dd>
						{selected.locations.length
							? selected.locations.join(', ')
							: 'No site recorded'}
					</dd>
				</dl>
				<a class="btn btn-sm" href="/media/{selected.representative_media_id}">
					<Icon name="play" size={12} /> Revisit encounter
				</a>
				{#if !selected.name.startsWith('Unidentified')}
					<BiologyPanel name={selected.name} aphiaId={selected.aphia_id} />
				{/if}
			</div>
		{:else}
			<EmptyState
				icon="passport"
				title="Pick a species"
				description="Select an entry to see your sighting history and sourced biology."
				compact
			/>
		{/if}
	</aside>
</div>

{#snippet card(e: PassportEntry)}
	{@const thumb = fileUrl(e.thumbnail_path)}
	<button
		class="card entry"
		class:selected={selected?.representative_encounter_id === e.representative_encounter_id}
		onclick={() => (selected = e)}
	>
		<div class="thumb" style:background-image={thumb ? `url("${thumb}")` : null}>
			{#if !thumb}<span class="no-picture"><Icon name="film" size={20} /> No picture</span
				>{/if}
			<span class="count">{sightingCount(e.encounter_count)}</span>
		</div>
		<div class="body">
			<div class="name truncate">{e.name}</div>
			<div class="meta truncate">{e.common_name ?? e.category}</div>
			<div class="meta faint">
				{fmtDate(e.last_seen_at)}
				{#if !e.unverified_only && e.unverified_encounter_count > 0}
					<span>· +{e.unverified_encounter_count} to check</span>
				{/if}
			</div>
		</div>
	</button>
{/snippet}

<style>
	.page {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: 1fr var(--inspector-width);
		gap: var(--space-3);
		padding: var(--space-3) var(--space-3) var(--space-3) var(--space-6);
	}
	.main {
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
		padding-top: var(--space-3);
	}
	.toolbar {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: var(--space-4);
	}
	.search {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		width: 18rem;
		color: var(--text-muted);
	}
	.to-check {
		white-space: nowrap;
	}
	.section-title {
		font-size: var(--text-lg);
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.section-head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
	}
	.unnamed {
		list-style: none;
		margin: 0;
		padding: var(--space-1);
	}
	.unnamed-row {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		width: 100%;
		padding: var(--space-2);
		border: 0;
		border-radius: var(--radius-md);
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.unnamed-row:hover {
		background: var(--bg-sunken);
	}
	.unnamed-row.selected {
		box-shadow: inset 0 0 0 2px var(--accent);
	}
	.mini {
		flex: none;
		width: 3.5rem;
		aspect-ratio: 4 / 3;
		display: grid;
		place-items: center;
		border-radius: var(--radius-sm);
		background: var(--video-bg) center / cover no-repeat;
		color: var(--sand-400);
	}
	.no-picture {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-xs);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(10.625rem, 1fr));
		gap: var(--space-3);
	}
	.entry {
		display: flex;
		flex-direction: column;
		padding: 0;
		text-align: left;
		color: inherit;
	}
	.entry.selected {
		box-shadow: 0 0 0 2px var(--accent);
	}
	.thumb {
		position: relative;
		aspect-ratio: 4 / 3;
		background: var(--video-bg) center / cover no-repeat;
		display: grid;
		place-items: center;
		color: var(--sand-400);
	}
	.count {
		position: absolute;
		right: 0.375rem;
		bottom: 0.375rem;
		font-size: var(--text-2xs);
		background: rgba(6, 18, 31, 0.7);
		color: #fff;
		padding: 0 0.25rem;
		border-radius: 3px;
	}
	.body {
		padding: var(--space-2) var(--space-3);
	}
	.name {
		font-weight: 600;
		font-size: var(--text-sm);
	}
	.meta {
		font-size: var(--text-xs);
		color: var(--text-muted);
	}
	.small {
		font-size: var(--text-xs);
	}
	.wishes {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		font-size: var(--text-sm);
	}
	.wishes li.done {
		color: var(--text-muted);
	}
	.detail {
		min-height: 0;
	}
	.hero {
		width: 100%;
		border-radius: var(--radius-md);
	}
	.center {
		display: grid;
		place-items: center;
		min-height: 10rem;
	}
</style>
