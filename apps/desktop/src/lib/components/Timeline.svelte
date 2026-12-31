<script lang="ts">
	import { formatTimecode } from '@reefchronicle/shared-types';

	export interface TimelineMarker {
		id: string;
		start_s: number;
		end_s: number;
		label: string;
		color?: string;
		lane?: number;
		selected?: boolean;
		dimmed?: boolean;
	}

	let {
		duration,
		currentTime,
		filmstrip = null,
		markers = [],
		onseek,
		onselect,
		pins = [],
		height = 56
	}: {
		duration: number;
		currentTime: number;
		filmstrip?: string | null;
		markers?: TimelineMarker[];
		onseek?: (t: number) => void;
		onselect?: (id: string) => void;
		/** Point-in-time pins (notes) drawn on the filmstrip. */
		pins?: { id: string; t_s: number; label: string }[];
		height?: number;
	} = $props();

	let track = $state<HTMLDivElement | null>(null);
	let hoverX = $state<number | null>(null);
	let dragging = $state(false);

	const pct = (t: number) =>
		duration > 0 ? Math.min(100, Math.max(0, (t / duration) * 100)) : 0;
	const hoverTime = $derived(
		hoverX != null && track ? (hoverX / track.clientWidth) * duration : null
	);
	const lanes = $derived(Math.max(1, ...markers.map((m) => (m.lane ?? 0) + 1)));

	function timeFromEvent(e: PointerEvent): number {
		if (!track) return 0;
		const r = track.getBoundingClientRect();
		const x = Math.min(Math.max(0, e.clientX - r.left), r.width);
		return (x / r.width) * duration;
	}

	function onPointerDown(e: PointerEvent) {
		if (!duration) return;
		dragging = true;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
		onseek?.(timeFromEvent(e));
	}
	function onPointerMove(e: PointerEvent) {
		if (!track) return;
		const r = track.getBoundingClientRect();
		hoverX = Math.min(Math.max(0, e.clientX - r.left), r.width);
		if (dragging) onseek?.(timeFromEvent(e));
	}
	function onPointerUp() {
		dragging = false;
	}
</script>

<div class="timeline" style:--lanes={lanes}>
	{#if markers.length > 0}
		<div class="markers" style:height="{lanes * 1.125}rem">
			{#each markers as m (m.id)}
				<button
					class="marker"
					class:selected={m.selected}
					class:dimmed={m.dimmed}
					style:left="{pct(m.start_s)}%"
					style:width="max(6px, {pct(m.end_s) - pct(m.start_s)}%)"
					style:top="{(m.lane ?? 0) * 1.125}rem"
					style:--marker-color={m.color ?? 'var(--teal)'}
					title="{m.label} · {formatTimecode(m.start_s)}–{formatTimecode(m.end_s)}"
					onclick={() => {
						onselect?.(m.id);
						onseek?.(m.start_s);
					}}
				>
					<span class="truncate">{m.label}</span>
				</button>
			{/each}
		</div>
	{/if}

	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="track"
		bind:this={track}
		style:height="{height / 16}rem"
		style:background-image={filmstrip ? `url("${filmstrip}")` : null}
		onpointerdown={onPointerDown}
		onpointermove={onPointerMove}
		onpointerup={onPointerUp}
		onpointerleave={() => {
			hoverX = null;
			dragging = false;
		}}
	>
		{#if !filmstrip}
			<div class="track-placeholder"></div>
		{/if}
		{#each markers as m (m.id)}
			<span
				class="range"
				class:selected={m.selected}
				style:left="{pct(m.start_s)}%"
				style:width="{Math.max(0.2, pct(m.end_s) - pct(m.start_s))}%"
				style:--marker-color={m.color ?? 'var(--teal)'}
			></span>
		{/each}
		{#each pins as p (p.id)}
			<button
				class="pin"
				style:left="{pct(p.t_s)}%"
				title="{formatTimecode(p.t_s)} · {p.label}"
				aria-label="Note at {formatTimecode(p.t_s)}"
				onpointerdown={(e) => e.stopPropagation()}
				onclick={() => onseek?.(p.t_s)}
			></button>
		{/each}
		{#if hoverTime != null && !dragging}
			<span class="hover" style:left="{hoverX}px"></span>
			<span class="tooltip mono" style:left="{hoverX}px">{formatTimecode(hoverTime)}</span>
		{/if}
		<span class="playhead" style:left="{pct(currentTime)}%">
			<span class="head"></span>
		</span>
	</div>

	<div class="scale mono">
		<span>00:00</span>
		<span>{formatTimecode(duration / 2)}</span>
		<span>{formatTimecode(duration)}</span>
	</div>
</div>

<style>
	.pin {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 3px;
		margin-left: -1px;
		padding: 0;
		border: none;
		background: var(--sand-300, #f2d28c);
		cursor: pointer;
		z-index: 2;
	}
	.pin::before {
		content: '';
		position: absolute;
		top: -1px;
		left: -4px;
		width: 0.6875rem;
		height: 0.5rem;
		background: inherit;
		border-radius: 2px;
	}
	.timeline {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		user-select: none;
	}
	.markers {
		position: relative;
	}
	.marker {
		position: absolute;
		height: 1rem;
		border: none;
		border-radius: 3px;
		background: var(--marker-color);
		color: var(--navy-950);
		font-size: var(--text-2xs);
		font-weight: 600;
		padding: 0 0.25rem;
		cursor: pointer;
		text-align: left;
		overflow: hidden;
		display: flex;
		align-items: center;
	}
	.marker:hover,
	.marker.selected {
		opacity: 1;
		box-shadow:
			0 0 0 2px var(--bg-panel),
			0 0 0 3px var(--marker-color);
		z-index: 2;
	}
	.marker.dimmed {
		opacity: 0.3;
	}
	.track {
		position: relative;
		border-radius: var(--radius-md);
		background-color: var(--video-bg);
		background-size: 100% 100%;
		background-repeat: no-repeat;
		cursor: crosshair;
		overflow: hidden;
		touch-action: none;
	}
	.track-placeholder {
		position: absolute;
		inset: 0;
		background: repeating-linear-gradient(
			90deg,
			var(--navy-800) 0 2px,
			var(--navy-900) 2px 1.75rem
		);
		opacity: 0.6;
	}
	.range {
		position: absolute;
		bottom: 0;
		height: 0.25rem;
		background: var(--marker-color);
		opacity: 0.9;
	}
	.range.selected {
		height: 100%;
		opacity: 0.22;
	}
	.hover {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 1px;
		background: rgba(255, 255, 255, 0.6);
		pointer-events: none;
	}
	.tooltip {
		position: absolute;
		top: 0.25rem;
		transform: translateX(-50%);
		background: rgba(6, 18, 31, 0.85);
		color: #fff;
		font-size: var(--text-2xs);
		padding: 1px 0.3125rem;
		border-radius: 3px;
		pointer-events: none;
	}
	.playhead {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 2px;
		background: var(--coral-400);
		transform: translateX(-1px);
		pointer-events: none;
	}
	.head {
		position: absolute;
		top: -1px;
		left: -5px;
		width: 0.75rem;
		height: 0.5rem;
		background: var(--coral-400);
		clip-path: polygon(0 0, 100% 0, 50% 100%);
	}
	.scale {
		display: flex;
		justify-content: space-between;
		font-size: var(--text-2xs);
		color: var(--text-faint);
		padding: 0 2px;
	}
</style>
