import { describe, expect, it } from 'vitest';
import {
	formatDuration,
	formatPercent,
	formatTimecode,
	rankSummary,
	titleCase,
	verificationMeta
} from './format';

describe('format helpers', () => {
	it('timecodes', () => {
		expect(formatTimecode(512.3)).toBe('08:32');
		expect(formatTimecode(3725)).toBe('1:02:05');
		expect(formatTimecode(null)).toBe('--:--');
	});
	it('durations and percentages', () => {
		expect(formatDuration(2880)).toBe('48 min');
		expect(formatDuration(5400)).toBe('1 h 30 min');
		expect(formatPercent(0.891)).toBe('89%');
		expect(formatPercent(null)).toBe('—');
	});
	it('verification metadata never crashes on unknown states', () => {
		expect(verificationMeta('AI_UNVERIFIED').label).toMatch(/unverified/i);
		expect(verificationMeta('WHATEVER').cls).toBe('badge-ghost');
	});
	it('rank summary follows taxonomic order', () => {
		const r = rankSummary({
			species: { name: 'Acropora millepora', confidence: 0.41 },
			genus: { name: 'Acropora', confidence: 0.89 },
			kingdom: { name: 'Animalia' }
		});
		expect(r.map((x) => x.rank)).toEqual(['kingdom', 'genus', 'species']);
		expect(titleCase('PUBLIC_APPROXIMATE_LOCATION')).toBe('Public Approximate Location');
	});
});
