/**
 * Overlay geometry for video tracks. Keyframes carry normalized [0,1] coordinates at
 * presentation times `t_s`; between keyframes we interpolate linearly. Never assumes a
 * constant frame rate.
 */

export type Box = [number, number, number, number]; // x, y, w, h normalized
export type Point = [number, number];

export interface Keyframe {
	t_s: number;
	bbox?: Box;
	polygon?: Point[];
	visible?: boolean;
}

export interface OverlayShape {
	bbox?: Box;
	polygon?: Point[];
	/** 0..1 confidence that the object is on screen at this time (0 between lost frames). */
	presence: number;
}

/** Rendered video rectangle inside a view (letterboxing), in view pixels. */
export interface ContentRect {
	x: number;
	y: number;
	width: number;
	height: number;
}

export function contentRect(
	viewW: number,
	viewH: number,
	videoW: number,
	videoH: number
): ContentRect {
	if (!viewW || !viewH || !videoW || !videoH) return { x: 0, y: 0, width: viewW, height: viewH };
	const scale = Math.min(viewW / videoW, viewH / videoH);
	const width = videoW * scale;
	const height = videoH * scale;
	return { x: (viewW - width) / 2, y: (viewH - height) / 2, width, height };
}

const lerp = (a: number, b: number, f: number) => a + (b - a) * f;

function lerpBox(a: Box, b: Box, f: number): Box {
	return [lerp(a[0], b[0], f), lerp(a[1], b[1], f), lerp(a[2], b[2], f), lerp(a[3], b[3], f)];
}

/** Interpolates polygons with the same vertex count; otherwise snaps to the nearer keyframe. */
function lerpPolygon(a: Point[], b: Point[], f: number): Point[] {
	if (a.length !== b.length) return f < 0.5 ? a : b;
	return a.map((p, i) => [lerp(p[0], b[i]![0], f), lerp(p[1], b[i]![1], f)] as Point);
}

/**
 * Shape at time `t`. Returns null outside the track's keyframe span (plus `holdS` of slack at
 * each end so a shape does not vanish between the last keyframe and the next decode).
 */
export function shapeAt(keyframes: Keyframe[], t: number, holdS = 0.3): OverlayShape | null {
	if (keyframes.length === 0) return null;
	const first = keyframes[0]!;
	const last = keyframes[keyframes.length - 1]!;
	if (t < first.t_s - holdS || t > last.t_s + holdS) return null;
	if (t <= first.t_s) return toShape(first);
	if (t >= last.t_s) return toShape(last);
	let lo = 0;
	let hi = keyframes.length - 1;
	while (hi - lo > 1) {
		const mid = (lo + hi) >> 1;
		if (keyframes[mid]!.t_s <= t) lo = mid;
		else hi = mid;
	}
	const a = keyframes[lo]!;
	const b = keyframes[hi]!;
	const span = b.t_s - a.t_s;
	const f = span > 0 ? (t - a.t_s) / span : 0;
	const aVisible = a.visible !== false;
	const bVisible = b.visible !== false;
	if (!aVisible && !bVisible) return { presence: 0 };
	if (!aVisible || !bVisible) {
		const shown = aVisible ? a : b;
		return { ...toShape(shown), presence: 0.5 };
	}
	return {
		bbox: a.bbox && b.bbox ? lerpBox(a.bbox, b.bbox, f) : (a.bbox ?? b.bbox),
		polygon:
			a.polygon && b.polygon
				? lerpPolygon(a.polygon, b.polygon, f)
				: (a.polygon ?? b.polygon),
		presence: 1
	};
}

function toShape(k: Keyframe): OverlayShape {
	return { bbox: k.bbox, polygon: k.polygon, presence: k.visible === false ? 0 : 1 };
}

/** Maps normalized coordinates into view pixels using the rendered content rect. */
export function toPixels(rect: ContentRect, p: Point): Point {
	return [rect.x + p[0] * rect.width, rect.y + p[1] * rect.height];
}

export function boxToPixels(rect: ContentRect, b: Box): ContentRect {
	return {
		x: rect.x + b[0] * rect.width,
		y: rect.y + b[1] * rect.height,
		width: b[2] * rect.width,
		height: b[3] * rect.height
	};
}

export function polygonPoints(rect: ContentRect, poly: Point[]): string {
	return poly
		.map((p) => toPixels(rect, p))
		.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`)
		.join(' ');
}

/**
 * Builds keyframes for a track when only a summary is available (older syncs without
 * per-frame geometry): the first box held across the span.
 */
export function keyframesFromSummary(track: {
	start_s?: number;
	end_s?: number;
	bbox_first?: number[];
}): Keyframe[] {
	const b = track.bbox_first;
	if (!b || b.length !== 4 || track.start_s == null) return [];
	const box: Box = [b[0]!, b[1]!, b[2]!, b[3]!];
	const end = track.end_s ?? track.start_s;
	return end > track.start_s
		? [
				{ t_s: track.start_s, bbox: box },
				{ t_s: end, bbox: box }
			]
		: [{ t_s: track.start_s, bbox: box }];
}

/**
 * Keyframes for a synced track: the per-frame geometry the desktop uploaded when present
 * (malformed entries dropped), otherwise the held first box from the summary.
 */
export function keyframesForTrack(track: {
	start_s?: number;
	end_s?: number;
	bbox_first?: number[];
	keyframes?: { t_s: number; bbox: number[]; polygon?: number[][]; visible?: boolean }[];
}): Keyframe[] {
	const synced = (track.keyframes ?? []).flatMap((k): Keyframe[] => {
		if (!Number.isFinite(k?.t_s) || k.bbox?.length !== 4) return [];
		const polygon = (k.polygon ?? []).filter((p) => p.length === 2) as Point[];
		return [
			{
				t_s: k.t_s,
				bbox: k.bbox as Box,
				polygon: polygon.length >= 3 ? polygon : undefined,
				visible: k.visible
			}
		];
	});
	return synced.length > 0 ? synced : keyframesFromSummary(track);
}
