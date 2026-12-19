import {
	boxToPixels,
	contentRect,
	keyframesForTrack,
	keyframesFromSummary,
	polygonPoints,
	shapeAt,
	type Keyframe
} from '../lib/overlay';

describe('overlay interpolation', () => {
	const kfs: Keyframe[] = [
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
			t_s: 12,
			bbox: [0.3, 0.1, 0.2, 0.2],
			polygon: [
				[0.3, 0.1],
				[0.5, 0.1],
				[0.5, 0.3]
			]
		},
		{ t_s: 13, visible: false },
		{ t_s: 14, visible: false }
	];

	it('interpolates boxes and polygons linearly between keyframes by time (not frame index)', () => {
		const s = shapeAt(kfs, 11)!;
		expect(s.presence).toBe(1);
		expect(s.bbox![0]).toBeCloseTo(0.2);
		expect(s.polygon![1]![0]).toBeCloseTo(0.4);
	});

	it('handles the edges, occlusion and out-of-range times', () => {
		expect(shapeAt(kfs, 10)!.bbox).toEqual([0.1, 0.1, 0.2, 0.2]);
		expect(shapeAt(kfs, 9.8)!.presence).toBe(1); // within hold slack
		expect(shapeAt(kfs, 9)).toBeNull();
		expect(shapeAt(kfs, 12.5)!.presence).toBe(0.5); // leaving the frame
		expect(shapeAt(kfs, 13.5)!.presence).toBe(0); // lost
		expect(shapeAt(kfs, 20)).toBeNull();
		expect(shapeAt([], 1)).toBeNull();
	});

	it('snaps polygons with different vertex counts', () => {
		const s = shapeAt(
			[
				{
					t_s: 0,
					polygon: [
						[0, 0],
						[1, 0],
						[1, 1]
					]
				},
				{
					t_s: 1,
					polygon: [
						[0, 0],
						[1, 0],
						[1, 1],
						[0, 1]
					]
				}
			],
			0.7
		)!;
		expect(s.polygon).toHaveLength(4);
	});

	it('maps normalized coordinates through the letterboxed content rect', () => {
		const rect = contentRect(400, 400, 1920, 1080); // 16:9 in a square view
		expect(rect.width).toBe(400);
		expect(rect.height).toBeCloseTo(225);
		expect(rect.y).toBeCloseTo(87.5);
		const b = boxToPixels(rect, [0.5, 0.5, 0.25, 0.25]);
		expect(b.x).toBe(200);
		expect(b.y).toBeCloseTo(87.5 + 112.5);
		expect(
			polygonPoints(rect, [
				[0, 0],
				[1, 1]
			])
		).toBe('0.0,87.5 400.0,312.5');
	});

	it('builds held keyframes from a track summary', () => {
		expect(
			keyframesFromSummary({ start_s: 5, end_s: 8, bbox_first: [0, 0, 0.5, 0.5] })
		).toHaveLength(2);
		expect(keyframesFromSummary({ start_s: 5, bbox_first: [0, 0, 0.5, 0.5] })).toHaveLength(1);
		expect(keyframesFromSummary({ start_s: 5 })).toEqual([]);
	});

	it('prefers synced per-frame keyframes and drops malformed entries', () => {
		const kfs = keyframesForTrack({
			start_s: 1,
			end_s: 3,
			bbox_first: [0, 0, 0.5, 0.5],
			keyframes: [
				{
					t_s: 1,
					bbox: [0.1, 0.1, 0.2, 0.2],
					polygon: [
						[0.1, 0.1],
						[0.3, 0.1],
						[0.2, 0.3]
					]
				},
				{ t_s: 2, bbox: [0.1, 0.1] },
				{ t_s: 2.5, bbox: [0.2, 0.1, 0.2, 0.2], visible: false },
				{ t_s: 3, bbox: [0.3, 0.1, 0.2, 0.2], polygon: [[0.3, 0.1]] }
			]
		});
		expect(kfs.map((k) => k.t_s)).toEqual([1, 2.5, 3]);
		expect(kfs[0]!.polygon).toHaveLength(3);
		expect(kfs[2]!.polygon).toBeUndefined();
		expect(shapeAt(kfs, 2.6)?.presence).toBe(0.5);
		expect(
			keyframesForTrack({ start_s: 5, bbox_first: [0, 0, 0.5, 0.5], keyframes: [] })
		).toEqual(keyframesFromSummary({ start_s: 5, bbox_first: [0, 0, 0.5, 0.5] }));
	});
});
