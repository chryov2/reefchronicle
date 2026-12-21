/**
 * "Clear water" view: per-channel level stretch of the playing video, from black and white
 * points the desktop measured on the filmstrip (`media_color_levels`). Display only: the video
 * file is never changed. Gains are capped so noise in a nearly empty red channel is not blown
 * up; balancing channel averages ("grey world") was tried and turned white fish orange in blue
 * water, so it is not used.
 */

export type Rgb = [number, number, number];

export interface ColorLevels {
	t_s: number;
	lo: Rgb;
	hi: Rgb;
}

export interface ChannelTransfer {
	slope: Rgb;
	intercept: Rgb;
}

export const MAX_GAIN = 3;
export const IDENTITY: ChannelTransfer = { slope: [1, 1, 1], intercept: [0, 0, 0] };

const map3 = (f: (c: 0 | 1 | 2) => number): Rgb => [f(0), f(1), f(2)];

/** Averages each sample with its neighbours so the correction does not flicker between tiles. */
export function smoothLevels(levels: ColorLevels[], radius = 1): ColorLevels[] {
	return levels.map((l, i) => {
		const window = levels.slice(Math.max(0, i - radius), i + radius + 1);
		const mean = (key: 'lo' | 'hi') =>
			map3((c) => window.reduce((s, w) => s + w[key][c], 0) / window.length);
		return { t_s: l.t_s, lo: mean('lo'), hi: mean('hi') };
	});
}

/** Levels at time `t`, linearly interpolated between samples (sorted by time). */
export function levelsAt(levels: ColorLevels[], t: number): ColorLevels | null {
	if (levels.length === 0) return null;
	if (t <= levels[0]!.t_s) return levels[0]!;
	const last = levels[levels.length - 1]!;
	if (t >= last.t_s) return last;
	const i = levels.findIndex((l) => l.t_s > t);
	const a = levels[i - 1]!;
	const b = levels[i]!;
	const f = (t - a.t_s) / (b.t_s - a.t_s || 1);
	const mix = (x: Rgb, y: Rgb) => map3((c) => x[c] + (y[c] - x[c]) * f);
	return { t_s: t, lo: mix(a.lo, b.lo), hi: mix(a.hi, b.hi) };
}

/** Linear transfer `out = slope * in + intercept` per channel, at `strength` 0..1. */
export function transferFor(level: ColorLevels | null, strength: number): ChannelTransfer {
	const s = Math.min(1, Math.max(0, strength));
	if (!level || s === 0) return IDENTITY;
	const gain = map3((c) => Math.min(MAX_GAIN, 1 / Math.max(level.hi[c] - level.lo[c], 1e-3)));
	return {
		slope: map3((c) => 1 + s * (gain[c] - 1)),
		intercept: map3((c) => -s * level.lo[c] * gain[c])
	};
}
