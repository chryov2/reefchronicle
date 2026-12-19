<script lang="ts">
	import type { VideoTelemetryProfile } from '@reefchronicle/shared-types';
	import { TELEMETRY_SOURCE_LABELS, formatTimecode, sampleAt } from '@reefchronicle/shared-types';
	import Icon from './Icon.svelte';

	/**
	 * Depth (inverted) and temperature against video time, with the playhead and an alignment
	 * control per stream. Nothing is drawn for quantities a stream does not record.
	 */
	let {
		profiles,
		duration,
		currentTime,
		onseek,
		onoffset,
		onsuggest,
		height = 110
	}: {
		profiles: VideoTelemetryProfile[];
		duration: number;
		currentTime: number;
		onseek?: (t: number) => void;
		onoffset?: (streamId: string, offsetS: number) => void;
		onsuggest?: (streamId: string) => Promise<number | null>;
		height?: number;
	} = $props();

	let width = $state(600);
	let svg = $state<SVGSVGElement | null>(null);
	let editing = $state<string | null>(null);
	let offsetDraft = $state(0);

	$effect(() => {
		if (!svg) return;
		const ro = new ResizeObserver(([e]) => e && (width = e.contentRect.width));
		ro.observe(svg);
		return () => ro.disconnect();
	});

	const PAD = { l: 36, r: 36, t: 8, b: 4 };
	const plotW = $derived(Math.max(10, width - PAD.l - PAD.r));
	const plotH = $derived(height - PAD.t - PAD.b);

	const depthProfile = $derived(profiles.find((p) => p.samples.some((s) => s.depth_m != null)));
	const tempProfile = $derived(profiles.find((p) => p.samples.some((s) => s.temp_c != null)));

	const maxDepth = $derived(
		Math.max(1, ...(depthProfile?.samples.map((s) => s.depth_m ?? 0) ?? [0])) * 1.05
	);
	const tempRange = $derived.by(() => {
		const temps =
			tempProfile?.samples.map((s) => s.temp_c).filter((t): t is number => t != null) ?? [];
		if (temps.length === 0) return null;
		const lo = Math.min(...temps);
		const hi = Math.max(...temps);
		const pad = Math.max(0.5, (hi - lo) * 0.15);
		return { lo: lo - pad, hi: hi + pad };
	});

	const x = (t: number) =>
		PAD.l + (duration > 0 ? Math.min(Math.max(t, 0), duration) / duration : 0) * plotW;
	const yDepth = (d: number) => PAD.t + (d / maxDepth) * plotH;
	const yTemp = (c: number) =>
		tempRange
			? PAD.t + plotH - ((c - tempRange.lo) / (tempRange.hi - tempRange.lo)) * plotH
			: 0;

	function path(
		samples: VideoTelemetryProfile['samples'],
		pick: (s: VideoTelemetryProfile['samples'][number]) => number | undefined,
		y: (v: number) => number
	) {
		let d = '';
		let pen = false;
		for (const s of samples) {
			if (s.t_s < -1 || (duration > 0 && s.t_s > duration + 1)) continue;
			const v = pick(s);
			if (v == null) {
				pen = false;
				continue;
			}
			d += `${pen ? 'L' : 'M'}${x(s.t_s).toFixed(1)},${y(v).toFixed(1)}`;
			pen = true;
		}
		return d;
	}

	const depthPath = $derived(
		depthProfile ? path(depthProfile.samples, (s) => s.depth_m, yDepth) : ''
	);
	const depthArea = $derived(
		depthPath ? `${depthPath}L${x(duration).toFixed(1)},${PAD.t}L${PAD.l},${PAD.t}Z` : ''
	);
	const tempPath = $derived(tempProfile ? path(tempProfile.samples, (s) => s.temp_c, yTemp) : '');

	const now = $derived({
		depth: depthProfile ? sampleAt(depthProfile.samples, currentTime)?.depth_m : undefined,
		temp: tempProfile ? sampleAt(tempProfile.samples, currentTime)?.temp_c : undefined
	});

	const depthTicks = $derived([0, maxDepth / 2, maxDepth].map((d) => Math.round(d)));

	function seekFromEvent(e: PointerEvent) {
		if (!svg || !duration) return;
		const r = svg.getBoundingClientRect();
		const t = ((e.clientX - r.left - PAD.l) / plotW) * duration;
		onseek?.(Math.min(Math.max(0, t), duration));
	}

	function startEdit(p: VideoTelemetryProfile) {
		editing = p.stream_id;
		offsetDraft = p.offset_s;
	}
	function nudge(delta: number) {
		offsetDraft = Math.round((offsetDraft + delta) * 1000) / 1000;
	}
	function commit() {
		if (editing) onoffset?.(editing, offsetDraft);
		editing = null;
	}
	async function suggest() {
		if (!editing || !onsuggest) return;
		const s = await onsuggest(editing);
		if (s != null) offsetDraft = s;
	}
</script>

<div class="profile">
	<div class="legend small">
		{#if depthProfile}
			<span class="key depth">Depth</span>
			<span class="mono">{now.depth != null ? `${now.depth.toFixed(1)} m` : '—'}</span>
		{/if}
		{#if tempProfile}
			<span class="key temp">Temp</span>
			<span class="mono">{now.temp != null ? `${now.temp.toFixed(1)} °C` : '—'}</span>
		{/if}
		<span class="grow"></span>
		{#each profiles as p (p.stream_id)}
			{#if editing === p.stream_id}
				<span class="align-edit">
					<span class="muted">{TELEMETRY_SOURCE_LABELS[p.source]} offset</span>
					<button class="btn btn-sm" onclick={() => nudge(-10)} title="−10 s">−10</button>
					<button class="btn btn-sm" onclick={() => nudge(-1)} title="−1 s">−1</button>
					<input
						class="input offset mono"
						type="number"
						step="0.1"
						bind:value={offsetDraft}
						aria-label="Offset in seconds"
					/>
					<button class="btn btn-sm" onclick={() => nudge(1)} title="+1 s">+1</button>
					<button class="btn btn-sm" onclick={() => nudge(10)} title="+10 s">+10</button>
					{#if onsuggest}<button
							class="btn btn-sm"
							onclick={suggest}
							title="Estimate from camera and dive-computer clocks">Clock</button
						>{/if}
					<button class="btn btn-sm btn-primary" onclick={commit}>Apply</button>
					<button class="btn btn-sm btn-ghost" onclick={() => (editing = null)}
						>Cancel</button
					>
				</span>
			{:else}
				<button
					class="btn btn-sm btn-ghost align"
					onclick={() => startEdit(p)}
					title="telemetry time = video time + offset"
				>
					<Icon name="clock" size={12} />
					{TELEMETRY_SOURCE_LABELS[p.source]}: {p.offset_s >= 0
						? '+'
						: ''}{p.offset_s.toFixed(1)} s
					<span class="badge {p.method === 'MANUAL' ? 'badge-accent' : ''}"
						>{p.method === 'AUTO_CLOCK' ? 'clock' : p.method.toLowerCase()}</span
					>
				</button>
			{/if}
		{/each}
	</div>

	<svg
		bind:this={svg}
		{height}
		width="100%"
		role="img"
		aria-label="Depth and temperature profile"
		onpointerdown={seekFromEvent}
		onpointermove={(e) => e.buttons === 1 && seekFromEvent(e)}
	>
		{#if depthProfile}
			{#each depthTicks as d (d)}
				<line x1={PAD.l} x2={PAD.l + plotW} y1={yDepth(d)} y2={yDepth(d)} class="grid" />
				<text x={PAD.l - 4} y={yDepth(d) + 3} class="tick" text-anchor="end">{d} m</text>
			{/each}
			<path d={depthArea} class="depth-area" />
			<path d={depthPath} class="depth-line" />
		{/if}
		{#if tempProfile && tempRange}
			<text x={PAD.l + plotW + 4} y={PAD.t + 8} class="tick temp"
				>{tempRange.hi.toFixed(0)}°</text
			>
			<text x={PAD.l + plotW + 4} y={PAD.t + plotH} class="tick temp"
				>{tempRange.lo.toFixed(0)}°</text
			>
			<path d={tempPath} class="temp-line" />
		{/if}
		{#if !depthProfile && !tempProfile}
			<text x={PAD.l + plotW / 2} y={height / 2} class="tick" text-anchor="middle"
				>No depth or temperature in the aligned telemetry</text
			>
		{/if}
		<line
			x1={x(currentTime)}
			x2={x(currentTime)}
			y1={PAD.t}
			y2={PAD.t + plotH}
			class="playhead"
		/>
		{#if depthProfile && now.depth != null}
			<circle cx={x(currentTime)} cy={yDepth(now.depth)} r="3.5" class="dot depth" />
		{/if}
		{#if tempProfile && now.temp != null}
			<circle cx={x(currentTime)} cy={yTemp(now.temp)} r="3.5" class="dot temp" />
		{/if}
	</svg>
	<div class="scale mono small faint">
		<span>00:00</span><span>{formatTimecode(duration)}</span>
	</div>
</div>

<style>
	.profile {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.legend {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		flex-wrap: wrap;
	}
	.small {
		font-size: var(--text-xs);
	}
	.key::before {
		content: '';
		display: inline-block;
		width: 10px;
		height: 3px;
		margin-right: 4px;
		vertical-align: middle;
		border-radius: 2px;
	}
	.key.depth::before {
		background: var(--ocean-400);
	}
	.key.temp::before {
		background: var(--coral-400);
	}
	.align {
		gap: 0.3rem;
	}
	.align-edit {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
	}
	.offset {
		width: 6rem;
		padding: 0.2rem 0.4rem;
	}
	svg {
		display: block;
		cursor: crosshair;
		touch-action: none;
		border-radius: var(--radius-md);
		background: var(--bg-sunken);
	}
	.grid {
		stroke: var(--border);
		stroke-width: 1;
	}
	.tick {
		font-size: 9px;
		fill: var(--text-faint);
		font-family: var(--font-mono);
	}
	.tick.temp {
		fill: var(--coral);
	}
	.depth-area {
		fill: var(--ocean-500);
		opacity: 0.15;
	}
	.depth-line {
		fill: none;
		stroke: var(--ocean-400);
		stroke-width: 1.6;
	}
	.temp-line {
		fill: none;
		stroke: var(--coral-400);
		stroke-width: 1.4;
		stroke-dasharray: 3 2;
	}
	.playhead {
		stroke: var(--coral-400);
		stroke-width: 1.5;
	}
	.dot.depth {
		fill: var(--ocean-400);
	}
	.dot.temp {
		fill: var(--coral-400);
	}
	.scale {
		display: flex;
		justify-content: space-between;
		padding: 0 2px 0 36px;
	}
</style>
