import { describe, expect, it } from 'vitest';
import { isExactName, needsName, sightingCount } from './passport';

const ai = (display_rank: string | null) => ({ unverified_only: true, display_rank });

describe('needsName', () => {
	it('is true for AI entries known only to order, class or nothing', () => {
		expect(['order', 'class', null].map((r) => needsName(ai(r)))).toEqual([true, true, true]);
	});

	it('keeps species, genus and family as proposals', () => {
		expect(['species', 'genus', 'family'].map((r) => needsName(ai(r)))).toEqual([
			false,
			false,
			false
		]);
	});

	it('never moves an entry somebody has reviewed', () => {
		expect(needsName({ unverified_only: false, display_rank: 'class' })).toBe(false);
	});
});

it('offers look-alikes only for exact names', () => {
	expect(['species', 'genus', 'family', null].every(isExactName)).toBe(true);
	expect(['order', 'class', 'phylum'].some(isExactName)).toBe(false);
});

it('counts sightings in words', () => {
	expect([sightingCount(1), sightingCount(8)]).toEqual(['1 sighting', '8 sightings']);
});
