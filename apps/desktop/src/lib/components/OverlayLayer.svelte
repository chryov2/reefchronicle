<script lang="ts">
	import { trackFrameAt, type TrackFrame } from '@reefchronicle/shared-types';
	import type { VideoRect } from './VideoPlayer.svelte';
	import { encounters, categoryColor } from '$lib/state/encounters.svelte';

	/**
	 * Canvas overlay drawn over the rendered video rect. Geometry is normalized, so it stays
	 * aligned through resizes and fullscreen. Redraws on every time change.
	 */
	let {
		rect,
		time,
		onpick
	}: {
		rect: VideoRect;
		time: number;
		/** Click on empty video area in normalized coordinates (for click-to-track). */
		onpick?: (point: [number, number]) => void;
	} = $props();

	let canvas = $state<HTMLCanvasElement | null>(null);

	interface Drawable {
		id: string;
		color: string;
		frame: TrackFrame;
		selected: boolean;
		label: string;
	}

	const drawables = $derived.by<Drawable[]>(() => {
		if (encounters.overlayMode === 'none') return [];
		const out: Drawable[] = [];
		for (const e of encounters.visible) {
			if (!encounters.showAll && e.id !== encounters.selectedId) continue;
			if (time < e.start_s - 0.75 || time > e.end_s + 0.75) continue;
			const track = encounters.trackFor(e);
			let frame: TrackFrame | null = null;
			if (track) {
				const g = encounters.geometries.get(track.id);
				if (g) frame = trackFrameAt(g, time);
				else if (track.bbox_first) frame = { t_s: time, bbox: track.bbox_first };
			} else if (e.seed_box) {
				frame = { t_s: time, bbox: e.seed_box.box };
			}
			if (!frame) continue;
			out.push({
				id: e.id,
				color: categoryColor(e.category),
				frame,
				selected: e.id === encounters.selectedId,
				label: e.identification?.display_name ?? e.category
			});
		}
		return out;
	});

	$effect(() => {
		const c = canvas;
		if (!c) return;
		const dpr = window.devicePixelRatio || 1;
		const w = Math.max(1, Math.round(rect.width));
		const h = Math.max(1, Math.round(rect.height));
		if (c.width !== w * dpr || c.height !== h * dpr) {
			c.width = w * dpr;
			c.height = h * dpr;
		}
		const ctx = c.getContext('2d');
		if (!ctx) return;
		ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
		ctx.clearRect(0, 0, w, h);
		const mode = encounters.overlayMode;
		const items = drawables;

		if (mode === 'spotlight' && items.length > 0) {
			ctx.save();
			ctx.fillStyle = 'rgba(4, 16, 26, 0.6)';
			ctx.fillRect(0, 0, w, h);
			ctx.globalCompositeOperation = 'destination-out';
			for (const d of items) {
				tracePath(ctx, d.frame, w, h, true);
				ctx.fill();
			}
			ctx.restore();
		}

		for (const d of items) {
			const lw = d.selected ? 3 : 2;
			ctx.lineWidth = lw;
			ctx.strokeStyle = d.color;
			ctx.fillStyle = d.color;
			ctx.setLineDash(d.frame.score != null && d.frame.score < 0.5 ? [6, 4] : []);
			if (mode === 'bbox') {
				const [x, y, bw, bh] = d.frame.bbox;
				ctx.strokeRect(x * w, y * h, bw * w, bh * h);
			} else if (mode === 'outline' || mode === 'spotlight') {
				tracePath(ctx, d.frame, w, h, mode === 'spotlight');
				ctx.stroke();
			} else if (mode === 'fill') {
				tracePath(ctx, d.frame, w, h, false);
				ctx.globalAlpha = d.selected ? 0.35 : 0.22;
				ctx.fill();
				ctx.globalAlpha = 1;
				ctx.stroke();
			}
			ctx.setLineDash([]);
			// Label chip above the box.
			const [x, y] = d.frame.bbox;
			const px = x * w;
			const py = Math.max(14, y * h - 6);
			ctx.font = `${d.selected ? 600 : 500} 12px ${getComputedStyle(c).fontFamily}`;
			const text = d.label;
			const tw = ctx.measureText(text).width + 10;
			ctx.fillStyle = d.selected ? d.color : 'rgba(6, 18, 31, 0.75)';
			roundRect(ctx, px, py - 14, tw, 18, 4);
			ctx.fill();
			ctx.fillStyle = d.selected ? '#06121f' : '#ffffff';
			ctx.fillText(text, px + 5, py);
		}
	});

	function tracePath(
		ctx: CanvasRenderingContext2D,
		frame: TrackFrame,
		w: number,
		h: number,
		preferBoxWhenNoPolygon: boolean
	) {
		ctx.beginPath();
		const poly = frame.polygon;
		if (poly && poly.length >= 3) {
			// Smooth closed curve: quadratic segments through the midpoints of the edges, with
			// each vertex as the control point, so outlines are not drawn as straight segments.
			const n = poly.length;
			const mid = (i: number): [number, number] => {
				const p = poly[i % n]!;
				const q = poly[(i + 1) % n]!;
				return [((p[0] + q[0]) / 2) * w, ((p[1] + q[1]) / 2) * h];
			};
			const start = mid(n - 1);
			ctx.moveTo(start[0], start[1]);
			for (let i = 0; i < n; i++) {
				const end = mid(i);
				ctx.quadraticCurveTo(poly[i]![0] * w, poly[i]![1] * h, end[0], end[1]);
			}
			ctx.closePath();
			ctx.lineJoin = 'round';
		} else {
			const [x, y, bw, bh] = frame.bbox;
			if (preferBoxWhenNoPolygon) {
				ctx.rect(x * w, y * h, bw * w, bh * h);
			} else {
				ctx.rect(x * w, y * h, bw * w, bh * h);
			}
		}
	}

	function roundRect(
		ctx: CanvasRenderingContext2D,
		x: number,
		y: number,
		w: number,
		h: number,
		r: number
	) {
		ctx.beginPath();
		ctx.moveTo(x + r, y);
		ctx.arcTo(x + w, y, x + w, y + h, r);
		ctx.arcTo(x + w, y + h, x, y + h, r);
		ctx.arcTo(x, y + h, x, y, r);
		ctx.arcTo(x, y, x + w, y, r);
		ctx.closePath();
	}

	function hit(nx: number, ny: number): string | null {
		for (const d of [...drawables].reverse()) {
			const [x, y, w, h] = d.frame.bbox;
			if (nx >= x && nx <= x + w && ny >= y && ny <= y + h) return d.id;
		}
		return null;
	}

	function onClick(e: MouseEvent) {
		if (!canvas) return;
		const r = canvas.getBoundingClientRect();
		const nx = (e.clientX - r.left) / r.width;
		const ny = (e.clientY - r.top) / r.height;
		const id = hit(nx, ny);
		if (id) encounters.selectedId = id;
		else if (e.altKey || e.metaKey) onpick?.([nx, ny]);
	}
</script>

<canvas
	bind:this={canvas}
	class="overlay-canvas"
	style:width="{rect.width}px"
	style:height="{rect.height}px"
	onclick={onClick}
	aria-hidden="true"
></canvas>

<style>
	.overlay-canvas {
		position: absolute;
		inset: 0;
		pointer-events: auto;
		cursor: crosshair;
	}
</style>
