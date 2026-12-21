import { describe, expect, it } from 'vitest';
import {
	IDENTITY,
	MAX_GAIN,
	levelsAt,
	smoothLevels,
	transferFor,
	type ColorLevels
} from './colorCorrection';

const blue: ColorLevels = { t_s: 0, lo: [0.0, 0.1, 0.2], hi: [0.5, 0.9, 1.0] };
const deep: ColorLevels = { t_s: 2, lo: [0.0, 0.1, 0.2], hi: [0.1, 0.9, 1.0] };

describe('clear water colour correction', () => {
	it('stretches each channel to its full range', () => {
		const t = transferFor(blue, 1);
		const apply = (c: 0 | 1 | 2, v: number) => t.slope[c] * v + t.intercept[c];
		expect(apply(0, 0.0)).toBeCloseTo(0);
		expect(apply(0, 0.5)).toBeCloseTo(1);
		expect(apply(1, 0.1)).toBeCloseTo(0);
		expect(apply(1, 0.9)).toBeCloseTo(1);
		expect(apply(2, 1.0)).toBeCloseTo(1);
	});

	it('caps the gain of a nearly empty channel', () => {
		expect(transferFor(deep, 1).slope[0]).toBe(MAX_GAIN);
	});

	it('blends towards the original with lower strength, and is off at zero', () => {
		expect(transferFor(blue, 0.5).slope[0]).toBeCloseTo(1.5);
		expect(transferFor(blue, 0)).toEqual(IDENTITY);
		expect(transferFor(null, 1)).toEqual(IDENTITY);
	});

	it('interpolates between samples and clamps at the ends', () => {
		expect(levelsAt([blue, deep], 1)!.hi[0]).toBeCloseTo(0.3);
		expect(levelsAt([blue, deep], -5)).toBe(blue);
		expect(levelsAt([blue, deep], 9)).toBe(deep);
		expect(levelsAt([], 1)).toBeNull();
	});

	it('smooths a one-tile outlier', () => {
		const odd = { ...blue, t_s: 1, hi: [0.2, 0.9, 1.0] as [number, number, number] };
		const smoothed = smoothLevels([blue, odd, { ...blue, t_s: 2 }]);
		expect(smoothed[1]!.hi[0]).toBeCloseTo(0.4);
	});
});
