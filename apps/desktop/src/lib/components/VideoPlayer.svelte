<script lang="ts">
	import type { Snippet } from 'svelte';
	import { formatTimecode } from '@reefchronicle/shared-types';
	import Icon from './Icon.svelte';
	import { levelsAt, smoothLevels, transferFor, type ColorLevels } from '$lib/colorCorrection';

	/** Rendered video rectangle inside the player (letterboxing applied), in CSS pixels. */
	export interface VideoRect {
		x: number;
		y: number;
		width: number;
		height: number;
		videoWidth: number;
		videoHeight: number;
	}

	let {
		src,
		poster = null,
		fps = 30,
		currentTime = $bindable(0),
		duration = $bindable(0),
		paused = $bindable(true),
		playbackRate = $bindable(1),
		overlay,
		onready,
		onerror,
		status,
		colorLevels = []
	}: {
		src: string | null;
		poster?: string | null;
		fps?: number;
		currentTime?: number;
		duration?: number;
		paused?: boolean;
		playbackRate?: number;
		/** Drawn over the video content box; receives the rendered rect and the current time. */
		overlay?: Snippet<[VideoRect, number]>;
		onready?: (info: { duration: number; width: number; height: number }) => void;
		onerror?: (message: string) => void;
		/** Optional status text shown over the video (e.g. "Generating proxy…"). */
		status?: string | null;
		/** Measured colour levels; enables the "clear water" view when present. */
		colorLevels?: ColorLevels[];
	} = $props();

	// Clear water view: display-only colour stretch, remembered per viewer.
	const PREF = 'reefchronicle.clearWater';
	function readPref(): { on: boolean; strength: number } {
		try {
			const v = JSON.parse(localStorage.getItem(PREF) ?? 'null');
			if (v && typeof v.on === 'boolean' && typeof v.strength === 'number') return v;
		} catch {
			/* storage unavailable */
		}
		return { on: false, strength: 1 };
	}
	const pref = readPref();
	let clearWater = $state(pref.on);
	let clearStrength = $state(pref.strength);
	$effect(() => {
		const v = JSON.stringify({ on: clearWater, strength: clearStrength });
		try {
			localStorage.setItem(PREF, v);
		} catch {
			/* storage unavailable */
		}
	});
	const filterId = `clear-water-${Math.random().toString(36).slice(2, 9)}`;
	const smoothed = $derived(smoothLevels(colorLevels));
	const canClear = $derived(smoothed.length > 0);
	const transfer = $derived(
		transferFor(clearWater && canClear ? levelsAt(smoothed, currentTime) : null, clearStrength)
	);

	let video = $state<HTMLVideoElement | null>(null);
	let container = $state<HTMLDivElement | null>(null);
	let stage = $state<HTMLDivElement | null>(null);
	let stageSize = $state({ width: 0, height: 0 });
	let videoSize = $state({ width: 0, height: 0 });
	let muted = $state(false);
	let error = $state<string | null>(null);
	let loading = $state(true);
	let scrubbing = $state(false);
	let showControls = $state(true);
	let hideTimer: ReturnType<typeof setTimeout> | null = null;
	let isFullscreen = $state(false);

	const SPEEDS = [0.25, 0.5, 1, 1.5, 2];
	const frameDuration = $derived(1 / Math.max(1, fps));

	const rect = $derived.by<VideoRect>(() => {
		const { width: W, height: H } = stageSize;
		const { width: vw, height: vh } = videoSize;
		if (!W || !H || !vw || !vh)
			return { x: 0, y: 0, width: W, height: H, videoWidth: vw, videoHeight: vh };
		const scale = Math.min(W / vw, H / vh);
		const width = vw * scale;
		const height = vh * scale;
		return {
			x: (W - width) / 2,
			y: (H - height) / 2,
			width,
			height,
			videoWidth: vw,
			videoHeight: vh
		};
	});

	$effect(() => {
		// The stage, not the whole player: the control bar below is not part of the picture.
		if (!stage) return;
		const ro = new ResizeObserver(([entry]) => {
			if (!entry) return;
			stageSize = { width: entry.contentRect.width, height: entry.contentRect.height };
		});
		ro.observe(stage);
		return () => ro.disconnect();
	});

	// Reset state when the source changes.
	$effect(() => {
		void src;
		error = null;
		loading = !!src;
		videoSize = { width: 0, height: 0 };
	});

	$effect(() => {
		if (video && video.playbackRate !== playbackRate) video.playbackRate = playbackRate;
	});

	// High-rate time updates while playing (requestVideoFrameCallback when available).
	$effect(() => {
		const v = video;
		if (!v) return;
		let handle = 0;
		let raf = 0;
		const hasRVFC = 'requestVideoFrameCallback' in v;
		const tick = () => {
			if (!scrubbing) currentTime = v.currentTime;
			if (hasRVFC)
				handle = (
					v as HTMLVideoElement & {
						requestVideoFrameCallback: (cb: () => void) => number;
					}
				).requestVideoFrameCallback(tick);
			else raf = requestAnimationFrame(tick);
		};
		tick();
		return () => {
			if (hasRVFC)
				(
					v as HTMLVideoElement & { cancelVideoFrameCallback: (h: number) => void }
				).cancelVideoFrameCallback(handle);
			else cancelAnimationFrame(raf);
		};
	});

	const fsChange = () => (isFullscreen = document.fullscreenElement === container);
	$effect(() => {
		document.addEventListener('fullscreenchange', fsChange);
		return () => document.removeEventListener('fullscreenchange', fsChange);
	});

	export function seek(t: number) {
		if (!video) return;
		const clamped = Math.min(Math.max(0, t), duration || t);
		video.currentTime = clamped;
		currentTime = clamped;
	}
	export function play() {
		void video?.play().catch(() => {});
	}
	export function pause() {
		video?.pause();
	}
	export function toggle() {
		if (!video) return;
		if (video.paused) play();
		else pause();
	}
	export function step(frames: number) {
		pause();
		seek((video?.currentTime ?? currentTime) + frames * frameDuration);
	}
	export function toggleFullscreen() {
		if (!container) return;
		if (document.fullscreenElement) void document.exitFullscreen();
		else void container.requestFullscreen();
	}

	function onLoaded() {
		if (!video) return;
		videoSize = { width: video.videoWidth, height: video.videoHeight };
		duration = Number.isFinite(video.duration) ? video.duration : 0;
		loading = false;
		onready?.({ duration, width: video.videoWidth, height: video.videoHeight });
	}

	function onError() {
		const code = video?.error?.code;
		const msg =
			code === 4
				? 'This file cannot be decoded by the built-in player. A playback proxy will be used once it is ready.'
				: `Playback error${code ? ` (code ${code})` : ''}`;
		error = msg;
		loading = false;
		onerror?.(msg);
	}

	function onScrub(e: Event) {
		const t = Number((e.target as HTMLInputElement).value);
		currentTime = t;
		if (video) video.currentTime = t;
	}

	function onkeydown(e: KeyboardEvent) {
		if (
			(e.target as HTMLElement)?.tagName === 'INPUT' &&
			(e.target as HTMLInputElement).type !== 'range'
		)
			return;
		switch (e.key) {
			case ' ':
			case 'k':
				e.preventDefault();
				toggle();
				break;
			case 'ArrowLeft':
				e.preventDefault();
				if (e.shiftKey) seek(currentTime - 5);
				else step(-1);
				break;
			case 'ArrowRight':
				e.preventDefault();
				if (e.shiftKey) seek(currentTime + 5);
				else step(1);
				break;
			case 'j':
				seek(currentTime - 10);
				break;
			case 'l':
				seek(currentTime + 10);
				break;
			case 'f':
				toggleFullscreen();
				break;
			case 'm':
				muted = !muted;
				break;
			case 'c':
				if (canClear) clearWater = !clearWater;
				break;
			case ',':
				step(-1);
				break;
			case '.':
				step(1);
				break;
		}
	}

	function bumpControls() {
		showControls = true;
		if (hideTimer) clearTimeout(hideTimer);
		hideTimer = setTimeout(() => {
			if (!paused && isFullscreen) showControls = false;
		}, 2500);
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
	class="player"
	class:fullscreen={isFullscreen}
	class:hide-controls={!showControls}
	bind:this={container}
	tabindex="0"
	role="application"
	aria-label="Video player"
	{onkeydown}
	onmousemove={bumpControls}
>
	<div class="stage" bind:this={stage}>
		<svg class="filters" aria-hidden="true" width="0" height="0">
			<filter id={filterId} color-interpolation-filters="sRGB">
				<feComponentTransfer>
					<feFuncR
						type="linear"
						slope={transfer.slope[0]}
						intercept={transfer.intercept[0]}
					/>
					<feFuncG
						type="linear"
						slope={transfer.slope[1]}
						intercept={transfer.intercept[1]}
					/>
					<feFuncB
						type="linear"
						slope={transfer.slope[2]}
						intercept={transfer.intercept[2]}
					/>
				</feComponentTransfer>
			</filter>
		</svg>
		{#if src}
			<!-- svelte-ignore a11y_media_has_caption -->
			<video
				bind:this={video}
				{src}
				poster={poster ?? undefined}
				bind:paused
				bind:muted
				preload="auto"
				playsinline
				style:filter={clearWater && canClear ? `url(#${filterId})` : null}
				onloadedmetadata={onLoaded}
				onerror={onError}
				ondurationchange={() =>
					video && (duration = Number.isFinite(video.duration) ? video.duration : 0)}
				onclick={toggle}
				ondblclick={toggleFullscreen}
			></video>
			{#if overlay && videoSize.width > 0}
				<div
					class="overlay"
					style:left="{rect.x}px"
					style:top="{rect.y}px"
					style:width="{rect.width}px"
					style:height="{rect.height}px"
				>
					{@render overlay(rect, currentTime)}
				</div>
			{/if}
		{/if}
		{#if !src}
			<div class="notice">
				<Icon name="film" size={28} />
				<span>{status ?? 'No playable source'}</span>
			</div>
		{:else if error}
			<div class="notice error"><Icon name="warning" /><span>{error}</span></div>
		{:else if loading}
			<div class="notice"><span class="spinner"></span><span>Loading video…</span></div>
		{/if}
		{#if status && src && !error}
			<div class="status-chip">{status}</div>
		{/if}
	</div>

	<div class="controls">
		<input
			class="scrub"
			type="range"
			min="0"
			max={duration || 0}
			step="0.001"
			value={currentTime}
			oninput={onScrub}
			onpointerdown={() => (scrubbing = true)}
			onpointerup={() => (scrubbing = false)}
			aria-label="Seek"
			disabled={!src || !duration}
		/>
		<div class="buttons">
			<button
				class="btn btn-ghost btn-icon"
				onclick={() => step(-1)}
				title="Previous frame (←)"
				aria-label="Previous frame"
				disabled={!src}
			>
				<Icon name="step-back" />
			</button>
			<button
				class="btn btn-ghost btn-icon play"
				onclick={toggle}
				title="Play/Pause (space)"
				aria-label={paused ? 'Play' : 'Pause'}
				disabled={!src}
			>
				<Icon name={paused ? 'play' : 'pause'} size={18} />
			</button>
			<button
				class="btn btn-ghost btn-icon"
				onclick={() => step(1)}
				title="Next frame (→)"
				aria-label="Next frame"
				disabled={!src}
			>
				<Icon name="step-forward" />
			</button>
			<span class="time mono selectable">
				{formatTimecode(currentTime, true)}
				<span class="faint">/ {formatTimecode(duration)}</span>
			</span>
			<span class="grow"></span>
			{#if canClear}
				{#if clearWater}
					<input
						class="strength"
						type="range"
						min="0"
						max="1"
						step="0.05"
						bind:value={clearStrength}
						aria-label="Clear water strength"
						title="Strength {Math.round(clearStrength * 100)}%"
					/>
				{/if}
				<button
					class="btn btn-ghost btn-icon"
					class:on={clearWater}
					onclick={() => (clearWater = !clearWater)}
					title="Clear water: restore colours lost underwater, view only (c)"
					aria-label="Clear water"
					aria-pressed={clearWater}
				>
					<Icon name="droplet" />
				</button>
			{/if}
			<label class="speed">
				<span class="sr-only">Playback speed</span>
				<select class="select" bind:value={playbackRate}>
					{#each SPEEDS as s (s)}<option value={s}>{s}×</option>{/each}
				</select>
			</label>
			<button
				class="btn btn-ghost btn-icon"
				onclick={() => (muted = !muted)}
				title="Mute (m)"
				aria-label={muted ? 'Unmute' : 'Mute'}
			>
				<Icon name={muted ? 'mute' : 'volume'} />
			</button>
			<button
				class="btn btn-ghost btn-icon"
				onclick={toggleFullscreen}
				title="Fullscreen (f)"
				aria-label="Fullscreen"
			>
				<Icon name="fullscreen" />
			</button>
		</div>
	</div>
</div>

<style>
	.player {
		display: flex;
		flex-direction: column;
		background: var(--video-bg);
		border-radius: var(--radius-lg);
		overflow: hidden;
		min-height: 0;
		height: 100%;
		outline: none;
		color: #e6eef6;
	}
	.player:focus-visible {
		box-shadow: inset var(--focus-ring);
	}
	.fullscreen {
		border-radius: 0;
	}
	.stage {
		position: relative;
		flex: 1;
		min-height: 0;
	}
	video {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: var(--video-bg);
		display: block;
	}
	.overlay {
		position: absolute;
		pointer-events: none;
	}
	.notice {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: var(--space-2);
		color: var(--sand-400);
		font-size: var(--text-sm);
		text-align: center;
		padding: var(--space-4);
		pointer-events: none;
	}
	.notice.error {
		color: var(--coral-400);
	}
	.status-chip {
		position: absolute;
		top: var(--space-2);
		left: var(--space-2);
		font-size: var(--text-xs);
		background: rgba(6, 18, 31, 0.7);
		padding: 0.2rem 0.5rem;
		border-radius: var(--radius-pill);
	}
	.controls {
		background: rgba(6, 18, 31, 0.92);
		padding: 0 var(--space-2) var(--space-1);
		transition: opacity var(--transition);
	}
	.hide-controls .controls {
		opacity: 0;
	}
	.fullscreen .controls {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
	}
	.scrub {
		width: 100%;
		margin: 0;
		height: 1.125rem;
		accent-color: var(--seafoam-300);
		cursor: pointer;
	}
	.buttons {
		display: flex;
		align-items: center;
		gap: 2px;
	}
	.buttons .btn {
		color: #e6eef6;
	}
	.buttons .btn:hover:not(:disabled) {
		background: rgba(255, 255, 255, 0.1);
	}
	.play {
		width: 2.4rem;
		height: 2.4rem;
	}
	.time {
		font-size: var(--text-xs);
		margin-left: var(--space-2);
	}
	.filters {
		position: absolute;
		width: 0;
		height: 0;
	}
	.buttons .btn.on {
		color: var(--seafoam-300);
		background: rgba(255, 255, 255, 0.1);
	}
	.strength {
		width: 5rem;
		accent-color: var(--seafoam-300);
	}
	.speed .select {
		width: auto;
		padding: 0.15rem 0.4rem;
		font-size: var(--text-xs);
		background: rgba(255, 255, 255, 0.08);
		border-color: transparent;
		color: inherit;
	}
</style>
