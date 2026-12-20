import { describe, expect, it } from 'vitest';
import {
	morphPolygons,
	resamplePolygon,
	sampleAt,
	trackFrameAt,
	type TrackGeometry
} from '@reefchronicle/shared-types';

const geometry: TrackGeometry = {
	track_id: 't',
	category: 'turtle',
	start_s: 10,
	end_s: 12,
	frames: [
		{
			t_s: 10,
			bbox: [0.1, 0.1, 0.2, 0.2],
			polygon: [
				[0.1, 0.1],
				[0.3, 0.1],
				[0.3, 0.3]
			]
		},
		{
			t_s: 11,
			bbox: [0.3, 0.1, 0.2, 0.2],
			polygon: [
				[0.3, 0.1],
				[0.5, 0.1],
				[0.5, 0.3]
			]
		},
		{ t_s: 11.5, bbox: [0.4, 0.1, 0.2, 0.2], visible: false },
		{
			t_s: 12,
			bbox: [0.5, 0.1, 0.2, 0.2],
			polygon: [
				[0.5, 0.1],
				[0.7, 0.1]
			]
		}
	]
};

describe('trackFrameAt', () => {
	it('interpolates boxes and same-length polygons between keyframes', () => {
		const f = trackFrameAt(geometry, 10.5)!;
		expect(f.bbox[0]).toBeCloseTo(0.2);
		expect(f.polygon?.[0]?.[0]).toBeCloseTo(0.2);
		expect(f.visible).toBe(true);
	});

	it('returns null outside the track and in occlusion gaps', () => {
		expect(trackFrameAt(geometry, 5)).toBeNull();
		expect(trackFrameAt(geometry, 20)).toBeNull();
		// Between a visible keyframe (11) and an invisible one (11.5): visible only near 11.
		expect(trackFrameAt(geometry, 11.1)).not.toBeNull();
		expect(trackFrameAt(geometry, 11.4)).toBeNull();
	});

	it('falls back to the nearer polygon when one is degenerate', () => {
		const f = trackFrameAt(geometry, 11.9)!;
		expect(f.polygon?.length).toBe(2);
	});

	it('clamps to the first and last keyframes within tolerance', () => {
		expect(trackFrameAt(geometry, 9.6)?.bbox[0]).toBe(0.1);
		expect(trackFrameAt(geometry, 12.4)?.bbox[0]).toBe(0.5);
	});
});

describe('sampleAt', () => {
	const samples = [
		{ t_s: 0, depth_m: 0, temp_c: 29 },
		{ t_s: 30, depth_m: 12, temp_c: 28 },
		{ t_s: 60, depth_m: 0 }
	];
	it('interpolates depth linearly and keeps missing fields undefined', () => {
		const s = sampleAt(samples, 15)!;
		expect(s.depth_m).toBeCloseTo(6);
		expect(s.temp_c).toBeCloseTo(28.5);
		const tail = sampleAt(samples, 45)!;
		expect(tail.depth_m).toBeCloseTo(6);
		expect(tail.temp_c).toBe(28);
	});
	it('tolerates a few seconds beyond the ends and nothing more', () => {
		expect(sampleAt(samples, -3)?.depth_m).toBe(0);
		expect(sampleAt(samples, 70)).toBeNull();
		expect(sampleAt([], 1)).toBeNull();
	});
});

describe('morphPolygons', () => {
	const square: [number, number][] = [
		[0, 0],
		[1, 0],
		[1, 1],
		[0, 1]
	];
	// The same square shifted right, with more vertices, starting elsewhere and wound the
	// other way: what consecutive keyframes from a mask tracer look like.
	const shifted: [number, number][] = [
		[3, 1],
		[2, 1],
		[2, 0.5],
		[2, 0],
		[2.5, 0],
		[3, 0],
		[3, 0.5]
	];

	it('resamples evenly along the outline', () => {
		const r = resamplePolygon(square, 8);
		expect(r).toHaveLength(8);
		expect(r[1]![0]).toBeCloseTo(0.5);
		expect(r[2]![0]).toBeCloseTo(1);
		expect(r[3]![1]).toBeCloseTo(0.5);
	});

	it('blends outlines with different vertex counts, start points and winding', () => {
		const mid = morphPolygons(square, shifted, 0.5, 16);
		expect(mid).toHaveLength(16);
		// Halfway is the square moved by 1, not a twisted shape.
		const xs = mid.map((p) => p[0]);
		const ys = mid.map((p) => p[1]);
		expect(Math.min(...xs)).toBeCloseTo(1);
		expect(Math.max(...xs)).toBeCloseTo(2);
		expect(Math.min(...ys)).toBeCloseTo(0);
		expect(Math.max(...ys)).toBeCloseTo(1);
	});

	it('returns the first outline at f = 0', () => {
		const start = morphPolygons(square, shifted, 0, 4);
		expect(start).toEqual(resamplePolygon(square, 4));
	});
});
