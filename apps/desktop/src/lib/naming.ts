import { TAXONOMIC_RANKS } from '@reefchronicle/shared-types';
import type { Identification, RankClaim, Taxon, TaxonomicRank } from '@reefchronicle/shared-types';

/** A name a person can give a sighting. */
export interface NameChoice {
	/** Stored and shown, e.g. "Chelonia mydas", "Acropora sp.", "Teleostei (class)". */
	display_name: string;
	rank: TaxonomicRank | null;
	common_name: string | null;
	aphia_id: number | null;
	ranks: Partial<Record<TaxonomicRank, RankClaim>> | null;
}

export function asRank(rank: string | null | undefined): TaxonomicRank | null {
	const r = rank?.trim().toLowerCase();
	return TAXONOMIC_RANKS.find((x) => x === r) ?? null;
}

/** Same wording as the worker's `display_name`, so one taxon never gets two spellings. */
export function displayName(name: string, rank: TaxonomicRank | null): string {
	const n = name.trim().replace(/\s+/g, ' ');
	if (!rank || rank === 'species') return n;
	if (rank === 'genus') return / sp\.$/.test(n) ? n : `${n} sp.`;
	return n.endsWith(`(${rank})`) ? n : `${n} (${rank})`;
}

export function englishName(taxon: Taxon): string | null {
	const found = taxon.common_names.find((c) =>
		['en', 'eng', 'english'].includes(c.language?.toLowerCase() ?? '')
	);
	return found?.name ?? null;
}

export function choiceFromTaxon(taxon: Taxon): NameChoice {
	const rank = asRank(taxon.rank);
	const ranks: NameChoice['ranks'] = {};
	for (const r of TAXONOMIC_RANKS) {
		const name = taxon[r];
		if (name) ranks[r] = { name, confidence: 1 };
	}
	if (rank && !ranks[rank]) ranks[rank] = { name: taxon.scientific_name, confidence: 1 };
	return {
		display_name: displayName(taxon.scientific_name, rank),
		rank,
		common_name: englishName(taxon),
		aphia_id: taxon.aphia_id,
		ranks
	};
}

/** The AI's other suggestions, without repeats of the current name. */
export function alternativeChoices(ident: Identification | null, limit = 4): NameChoice[] {
	const seen = new Set([ident?.display_name.toLowerCase()]);
	const out: NameChoice[] = [];
	for (const a of ident?.alternatives ?? []) {
		// Stored JSON: skip an entry without a name rather than break the screen.
		if (!a.scientific_name) continue;
		const rank = asRank(a.rank);
		const display_name = displayName(a.scientific_name, rank);
		if (seen.has(display_name.toLowerCase())) continue;
		seen.add(display_name.toLowerCase());
		out.push({
			display_name,
			rank,
			common_name: a.common_name ?? null,
			aphia_id: a.aphia_id ?? null,
			ranks: null
		});
		if (out.length === limit) break;
	}
	return out;
}

/** The taxon a scientific name refers to, only when it matches exactly (ignoring case). */
export function exactTaxon(name: string, taxa: Taxon[]): Taxon | undefined {
	const n = name
		.trim()
		.toLowerCase()
		.replace(/ sp\.$/, '')
		.replace(/ \([a-z]+\)$/, '');
	return taxa.find((t) => t.scientific_name.toLowerCase() === n);
}
