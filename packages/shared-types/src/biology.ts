import type { VerificationState } from './index';

// ─── Taxonomy and sourced biological facts (WoRMS / OBIS) ─────────────────────────────────

export interface CommonName {
	name: string;
	language: string | null;
	source: string;
}

export interface Taxon {
	id: string;
	aphia_id: number | null;
	scientific_name: string;
	rank: string | null;
	kingdom: string | null;
	phylum: string | null;
	class: string | null;
	order: string | null;
	family: string | null;
	genus: string | null;
	species: string | null;
	authority: string | null;
	status: string | null;
	common_names: CommonName[];
	source_provider: string | null;
	source_record_id: string | null;
	source_url: string | null;
	citation: string | null;
	valid_aphia_id: number | null;
	valid_name: string | null;
	retrieved_at: string | null;
	facts_retrieved_at: string | null;
}

export const FACT_FIELDS = [
	'description',
	'distribution',
	'habitat',
	'depth_range',
	'lifespan',
	'diet',
	'behavior',
	'ecological_importance',
	'conservation_status',
	'interesting_fact'
] as const;
export type FactField = (typeof FACT_FIELDS)[number];

export const FACT_FIELD_LABELS: Record<FactField, string> = {
	description: 'Description',
	distribution: 'Geographic distribution',
	habitat: 'Habitat',
	depth_range: 'Depth range',
	lifespan: 'Lifespan',
	diet: 'Diet',
	behavior: 'Behavior',
	ecological_importance: 'Ecological importance',
	conservation_status: 'Conservation status',
	interesting_fact: 'Interesting facts'
};

/** A single sourced statement. Facts are never generated; unknown fields have no fact. */
export interface BiologicalFact {
	id: string;
	taxon_id: string;
	field: FactField | string;
	value_text: string | null;
	value_json: unknown;
	source_provider: string;
	source_record_id: string | null;
	source_url: string | null;
	license: string | null;
	retrieved_at: string;
}

export interface TaxonProfile {
	taxon: Taxon;
	facts: BiologicalFact[];
	fields: { field: string; known: boolean }[];
	/** True when the cache could not be refreshed (no network); facts may be older. */
	offline: boolean;
	attribution: string[];
}

// ─── Marine Life Passport ──────────────────────────────────────────────────────────────────

export interface PassportEntry {
	name: string;
	display_rank: string | null;
	common_name: string | null;
	aphia_id: number | null;
	category: string;
	kind: string;
	first_seen_at: string | null;
	last_seen_at: string | null;
	/** Reviewed sightings only, unless `unverified_only`. Same for dates, dives and locations. */
	encounter_count: number;
	/** AI sightings of this entry that nobody has reviewed yet. */
	unverified_encounter_count: number;
	dive_count: number;
	locations: string[];
	thumbnail_path: string | null;
	representative_encounter_id: string;
	representative_media_id: string;
	best_state: VerificationState;
	unverified_only: boolean;
	in_passport: boolean;
	encounter_ids: string[];
}

export interface Passport {
	entries: PassportEntry[];
	species_count: number;
	genus_or_higher_count: number;
	unverified_count: number;
	/** Dives with at least one reviewed sighting. */
	dive_count: number;
	/** Reviewed sightings. */
	encounter_count: number;
	unverified_encounter_count: number;
}

export interface BucketItem {
	id: string;
	taxon_id: string | null;
	label: string;
	added_at: string;
	achieved_encounter_id: string | null;
	achieved_at: string | null;
}
