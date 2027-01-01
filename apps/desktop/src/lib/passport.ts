import type { PassportEntry } from '@reefchronicle/shared-types';

/** Ranks that still say which animal it was. Class, order and the like do not. */
const USEFUL_RANKS = new Set(['species', 'genus', 'family']);

/** An unreviewed AI entry too broad to be a find, e.g. "Teleostei (class)" or no name at all. */
export function needsName(e: Pick<PassportEntry, 'unverified_only' | 'display_rank'>): boolean {
	return e.unverified_only && !USEFUL_RANKS.has(e.display_rank ?? '');
}

/** One animal can be seen several times, so this counts sightings, not animals. */
export function sightingCount(n: number): string {
	return `${n} ${n === 1 ? 'sighting' : 'sightings'}`;
}
