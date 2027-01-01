<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { beforeNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { VERIFICATION_LABELS, formatTimecode } from '@reefchronicle/shared-types';
	import type { Encounter } from '@reefchronicle/shared-types';
	import TopBar from '$lib/components/TopBar.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import VideoPlayer from '$lib/components/VideoPlayer.svelte';
	import OverlayLayer from '$lib/components/OverlayLayer.svelte';
	import NamePicker from '$lib/components/NamePicker.svelte';
	import LookalikeOffer from '$lib/components/LookalikeOffer.svelte';
	import SightingGrid from '$lib/components/SightingGrid.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import * as api from '$lib/api/library';
	import type { NameChoice } from '$lib/naming';
	import { isExactName } from '$lib/passport';
	import { encounters } from '$lib/state/encounters.svelte';
	import { library } from '$lib/state/library.svelte';
	import { sightings } from '$lib/state/sightings.svelte';
	import { ui } from '$lib/state/ui.svelte';

	/** Checking is optional: "all" only shows the sightings, and is remembered for next time. */
	type View = 'check' | 'all';
	const VIEW_KEY = 'reefchronicle.sightings.view';
	let view = $state<View>('check');

	// The round is a snapshot: answering must not reorder or drop what "Previous" goes back to.
	let round = $state<Encounter[]>([]);
	let index = $state(0);
	let unsure = $state<Record<string, boolean>>({});
	let ready = $state(false);
	let busy = $state(false);
	let saying = $state('');
	/** Sightings that look like the one just named, offered before moving on. */
	let offer = $state<api.LookAlike[] | null>(null);
	/** A look-alike being played instead of the current sighting. */
	let peek = $state<Encounter | null>(null);
	let player = $state<VideoPlayer | null>(null);
	let currentTime = $state(0);
	let duration = $state(0);
	let paused = $state(true);

	const current = $derived<Encounter | null>(round[index] ?? null);
	const viewing = $derived(peek ?? current);
	const ident = $derived(current?.identification ?? null);
	const canMatch = $derived(
		!!current &&
			!current.mock &&
			!['AI_UNVERIFIED', 'REJECTED'].includes(current.verification_state) &&
			!!ident &&
			ident.source !== 'AI' &&
			isExactName(ident.display_rank)
	);
	const asset = $derived(current ? library.media[current.media_asset_id] : undefined);
	const dive = $derived(asset?.dive_id ? library.dive(asset.dive_id) : undefined);
	const source = $derived(asset ? api.playbackSource(asset) : { url: null, isProxy: false });
	const isOpen = (e: Encounter) => e.verification_state === 'AI_UNVERIFIED' && !unsure[e.id];
	const answered = $derived(round.filter((e) => !isOpen(e)).length);
	const confirmedCount = $derived(
		round.filter((e) => !['AI_UNVERIFIED', 'REJECTED'].includes(e.verification_state)).length
	);
	const removedCount = $derived(round.filter((e) => e.verification_state === 'REJECTED').length);
	const unsureCount = $derived(
		round.filter((e) => e.verification_state === 'AI_UNVERIFIED' && unsure[e.id]).length
	);
	const title = $derived.by(() => {
		const name = ident?.common_name ?? ident?.display_name;
		return name ? name.charAt(0).toUpperCase() + name.slice(1) : null;
	});

	async function startRound() {
		ready = false;
		await sightings.refresh();
		round = [...sightings.pending];
		goTo(0);
		unsure = {};
		ready = true;
	}

	/** Changes the view. Going back to checking starts at `first`, or at the first open one. */
	async function setView(next: View, first?: string) {
		offer = null;
		peek = null;
		if (next === 'check') {
			round = [...sightings.pending];
			const i = first ? round.findIndex((e) => e.id === first) : round.findIndex(isOpen);
			goTo(i === -1 ? round.length : i);
		}
		// The player is made again, so it must seek to the sighting again.
		shown = null;
		duration = 0;
		view = next;
		try {
			localStorage.setItem(VIEW_KEY, next);
		} catch {
			/* only the memory of the choice is lost */
		}
		await tick();
		document.querySelector<HTMLElement>('[data-view-title]')?.focus();
	}

	onMount(() => {
		const asked = page.url.searchParams.get('view');
		try {
			if ((asked ?? localStorage.getItem(VIEW_KEY)) === 'all') view = 'all';
		} catch {
			/* keep the default */
		}
		// The overlay is shared with the clip page: show one animal here, then put it back.
		const showAll = encounters.showAll;
		encounters.showAll = false;
		void startRound();
		return () => {
			encounters.showAll = showAll;
		};
	});

	// Before the next page opens: clearing it later pulls the sighting from under the clip page.
	beforeNavigate((nav) => {
		if (nav.to?.url.pathname !== page.url.pathname) encounters.selectedId = null;
	});

	$effect(() => {
		const e = viewing;
		if (!e || view !== 'check') return;
		const { id, media_asset_id } = e;
		let stale = false;
		if (!library.media[media_asset_id])
			library.loadMedia(media_asset_id).catch((err) => ui.error(err, 'Could not open clip'));
		(encounters.mediaId === media_asset_id
			? Promise.resolve()
			: encounters.load(media_asset_id)
		)
			.then(() => {
				if (!stale) encounters.selectedId = id;
			})
			.catch(() => {});
		return () => {
			stale = true;
		};
	});

	// An analysis that finishes while this page says "Nothing to check" starts a round.
	$effect(() => {
		if (ready && round.length === 0 && sightings.pending.length > 0) {
			round = [...sightings.pending];
			index = 0;
		}
	});

	// Open at the sighting and loop only that part.
	const startS = $derived(viewing?.start_s ?? 0);
	const endS = $derived(viewing ? Math.max(viewing.end_s, viewing.start_s + 1) : 0);
	let shown = $state<string | null>(null);
	$effect(() => {
		if (!player || duration <= 0 || !viewing) return;
		if (shown !== viewing.id) {
			shown = viewing.id;
			player.seek(startS);
			player.play();
		} else if (!paused && currentTime > endS + 0.3) {
			player.seek(startS);
		}
	});

	function goTo(i: number) {
		offer = null;
		peek = null;
		index = i;
	}

	function advance() {
		const later = round.findIndex((e, i) => i > index && isOpen(e));
		const any = later === -1 ? round.findIndex(isOpen) : later;
		goTo(any === -1 ? round.length : any);
	}

	function store(updated: Encounter) {
		const i = round.findIndex((x) => x.id === updated.id);
		if (i !== -1) round[i] = updated;
		delete unsure[updated.id];
		encounters.upsert(updated);
		sightings.reviewed(updated);
	}

	/** Shows look-alikes of the sighting just named. False when there are none to show. */
	async function offerLookalikes(id: string): Promise<boolean> {
		try {
			const found = await api.findLookalikes(id);
			if (current?.id !== id) return true;
			offer = found.length ? found : null;
			return found.length > 0;
		} catch (err) {
			ui.error(err, 'Could not look for look-alikes');
			return false;
		}
	}

	async function findMore() {
		if (!current || busy) return;
		busy = true;
		if (!(await offerLookalikes(current.id))) saying = 'No others look the same.';
		busy = false;
	}

	async function applyToLookalikes(ids: string[]) {
		const e = current;
		if (!e || busy || ids.length === 0) return;
		busy = true;
		try {
			const updated = await api.applyIdentification(e.id, ids);
			updated.forEach(store);
			saying = `${updated.length} more saved as ${ident?.display_name ?? 'confirmed'}.`;
			ui.toast('success', saying, 'The AI’s own suggestions are kept in their history.');
			if (current?.id === e.id) advance();
		} catch (err) {
			ui.error(err, 'Could not save the names');
		} finally {
			busy = false;
		}
	}

	async function review(action: 'confirm' | 'reject' | 'correct', choice?: NameChoice) {
		const e = current;
		if (!e || busy) return;
		busy = true;
		try {
			const updated = await api.reviewIdentification({
				encounter_id: e.id,
				action,
				display_name: choice?.display_name,
				display_rank: choice?.rank ?? undefined,
				common_name: choice?.common_name ?? undefined,
				aphia_id: choice?.aphia_id ?? undefined,
				ranks: choice?.ranks ?? undefined
			});
			store(updated);
			saying =
				action === 'reject'
					? 'Removed from your sightings.'
					: `Saved as ${updated.identification?.display_name ?? 'confirmed'}.`;
			if (current?.id !== e.id) return;
			if (canMatch && (await offerLookalikes(e.id))) return;
			advance();
		} catch (err) {
			ui.error(err, 'Could not save your answer');
		} finally {
			busy = false;
		}
	}

	function notSure() {
		if (!current || busy || !isOpen(current)) return;
		unsure[current.id] = true;
		saying = 'Left as unverified.';
		advance();
	}

	function focusNames() {
		document.querySelector<HTMLInputElement>('.answers input[type="search"]')?.focus();
	}

	function onKey(e: KeyboardEvent) {
		if (view !== 'check') return;
		if (e.metaKey || e.ctrlKey || e.altKey || e.repeat || !current) return;
		const tag = (e.target as HTMLElement)?.tagName;
		if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
		const key = e.key.toLowerCase();
		// No shortcut names a whole group: a second quick "Y" must not do that.
		if (offer) return;
		if (key === 'y' && ident) void review('confirm');
		else if (key === 'n') {
			e.preventDefault();
			focusNames();
		} else if (key === 'u') notSure();
		else if (key === 'p' && index > 0) goTo(index - 1);
	}
</script>

<svelte:window onkeydown={onKey} />

<TopBar crumbs={[{ label: 'Sightings' }]} />
<p class="sr" aria-live="polite">{saying}</p>

{#if !ready}
	<div class="center"><span class="spinner"></span></div>
{:else if sightings.error && sightings.all.length === 0}
	<div class="center">
		<EmptyState
			icon="warning"
			title="Could not load your sightings"
			description={sightings.error}
		/>
		<button class="btn" onclick={startRound}>Try again</button>
	</div>
{:else if view === 'all' && sightings.all.length > 0}
	<div class="list scroll">
		<div class="row">
			<h1 class="grow" tabindex="-1" data-view-title>All sightings</h1>
			{#if sightings.pending.length > 0}
				<button class="btn btn-primary" onclick={() => setView('check')}
					><Icon name="check" size={14} /> Check {sightings.pending.length} one by one</button
				>
			{/if}
		</div>
		<p class="muted small">
			Names marked “{VERIFICATION_LABELS.AI_UNVERIFIED}” are the AI’s guesses. You can check
			them any time.
		</p>
		<SightingGrid items={sightings.all} oncheck={(e) => setView('check', e.id)} />
	</div>
{:else if round.length === 0}
	<div class="center">
		<EmptyState
			icon="check"
			title="Nothing to check"
			description="When the AI finds animals or corals in your clips, you check them here."
		/>
		<div class="row">
			{#if sightings.all.length > 0}
				<button class="btn btn-primary" onclick={() => setView('all')}
					>See all sightings</button
				>
			{/if}
			<a class="btn" href="/dives">Go to dives</a>
		</div>
	</div>
{:else if !current}
	<div class="center">
		<EmptyState
			icon="check"
			title="All done"
			description={`${confirmedCount} confirmed · ${removedCount} removed · ${unsureCount} not sure`}
		/>
		<div class="row">
			<a class="btn btn-primary" href="/passport">Open your passport</a>
			<button class="btn" onclick={() => setView('all')}>See all sightings</button>
			{#if unsureCount > 0}
				<button class="btn" onclick={startRound}>Try the unsure ones again</button>
			{/if}
		</div>
	</div>
{:else}
	<div class="page">
		<section class="clip" aria-label="Clip">
			<div class="row">
				<h1 class="grow" tabindex="-1" data-view-title>
					{index + 1} of {round.length} to check
				</h1>
				<span class="muted small">
					{dive
						? `Dive #${dive.dive_number ?? '—'}${dive.site_name ? ` · ${dive.site_name}` : ''} · `
						: ''}{formatTimecode(current.start_s)} to {formatTimecode(current.end_s)}
				</span>
			</div>
			<div
				class="progress"
				role="progressbar"
				aria-label="Sightings checked"
				aria-valuemin="0"
				aria-valuemax={round.length}
				aria-valuenow={answered}
			>
				<span style:width="{(answered / round.length) * 100}%"></span>
			</div>
			<div class="video">
				{#if source.url}
					<VideoPlayer
						bind:this={player}
						src={source.url}
						poster={api.fileUrl(asset?.thumbnail_path)}
						bind:currentTime
						bind:duration
						bind:paused
					>
						{#snippet overlay(rect, time)}<OverlayLayer {rect} {time} />{/snippet}
					</VideoPlayer>
				{:else}
					{@const still = api.fileUrl(current.thumbnail_path)}
					{#if still}<img src={still} alt="Still from the clip" />{/if}
					<p class="small">The video file is not available.</p>
				{/if}
			</div>
			<div class="row">
				<button class="btn btn-sm" onclick={() => goTo(index - 1)} disabled={index === 0}
					><Icon name="chevron-left" size={12} /> Previous sighting</button
				>
				<a
					class="btn btn-sm btn-ghost"
					href="/media/{current.media_asset_id}?t={current.start_s}"
					><Icon name="film" size={12} /> Open full clip</a
				>
				<span class="grow"></span>
				<button class="btn btn-sm" onclick={() => setView('all')}
					>Skip checking, see all</button
				>
			</div>
		</section>

		<section class="answers panel scroll" aria-label="Your answer">
			{#if offer}
				<LookalikeOffer
					name={ident?.display_name ?? ''}
					found={offer}
					{busy}
					showing={peek?.id}
					onapply={applyToLookalikes}
					onskip={advance}
					onshow={(e) => (peek = e)}
				/>
			{:else}
				<div class="row wrap">
					<span
						class="badge {current.verification_state === 'AI_UNVERIFIED'
							? 'badge-warning'
							: current.verification_state === 'REJECTED'
								? 'badge-coral'
								: 'badge-success'}"
						>{VERIFICATION_LABELS[current.verification_state]}</span
					>
					{#if current.mock}<span class="badge badge-warning">demonstration data</span
						>{/if}
				</div>
				<div>
					<h2>{title ? `${title}?` : 'What is this?'}</h2>
					<p class="muted small">
						{#if ident?.common_name}{ident.display_name} ·{/if}
						{ident
							? 'The AI’s best match. Only you decide.'
							: `The AI found a ${current.category} but could not name it.`}
					</p>
				</div>

				<div class="choices">
					<button
						class="btn btn-primary"
						onclick={() => review('confirm')}
						disabled={busy || !ident}
						aria-keyshortcuts="y">Yes <kbd>Y</kbd></button
					>
					<button class="btn" onclick={focusNames} disabled={busy} aria-keyshortcuts="n"
						>No <kbd>N</kbd></button
					>
					<button
						class="btn"
						onclick={notSure}
						disabled={busy || !isOpen(current)}
						aria-keyshortcuts="u">Not sure <kbd>U</kbd></button
					>
				</div>

				<h3>{ident ? 'If not, pick the right name' : 'Pick a name'}</h3>
				{#key current.id}
					<NamePicker
						{ident}
						numbered
						disabled={busy}
						onchoose={(c) => void review('correct', c)}
					/>
				{/key}
				{#if canMatch}
					<button class="btn btn-sm" onclick={findMore} disabled={busy}
						><Icon name="search" size={12} /> Find others that look the same</button
					>
				{/if}
				<button
					class="btn btn-sm btn-ghost btn-danger"
					onclick={() => review('reject')}
					disabled={busy}><Icon name="x" size={12} /> Nothing there, remove it</button
				>
				<p class="muted small">
					“Not sure” keeps it unverified. Every answer is added to its history, and the
					AI’s own suggestion is kept.
				</p>
			{/if}
		</section>
	</div>
{/if}

<style>
	.page {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) clamp(20rem, 32vw, 26.25rem);
		gap: var(--space-5);
		padding: var(--space-5);
	}
	.list {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
		padding: var(--space-5);
	}
	h1:focus,
	h1:focus-visible {
		outline: none;
		box-shadow: none;
	}
	.clip {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		min-height: 0;
		min-width: 0;
	}
	h1 {
		font-size: var(--text-xl);
		white-space: nowrap;
	}
	.video {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: var(--space-2);
		border-radius: var(--radius-lg);
		overflow: hidden;
		background: var(--video-bg);
		color: #e6eef6;
	}
	.video p {
		text-align: center;
	}
	.video img {
		align-self: center;
		max-width: 100%;
		max-height: 80%;
	}
	.answers {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: var(--space-4);
		padding: var(--space-5);
		min-height: 0;
	}
	.answers > .btn {
		align-self: flex-start;
	}
	.choices {
		display: grid;
		grid-template-columns: 1fr 1fr 1.3fr;
		gap: var(--space-2);
	}
	.choices .btn {
		justify-content: center;
		min-height: 2.75rem;
	}
	kbd {
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		opacity: 0.8;
	}
	.small {
		font-size: var(--text-sm);
	}
	.wrap {
		flex-wrap: wrap;
	}
	.center {
		flex: 1;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: var(--space-4);
	}
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: 0;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
