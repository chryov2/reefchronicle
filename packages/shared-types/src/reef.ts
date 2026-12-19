import type { VerificationState, Visibility } from './index';

// ─── Conservation hierarchy and persistent reef entities (desktop local + API) ───────────────

export type ProjectStatus = 'PLANNING' | 'ACTIVE' | 'PAUSED' | 'COMPLETED';
export type EntityKind =
	| 'CORAL_COLONY'
	| 'CORAL_PATCH'
	| 'RESTORATION_COLONY'
	| 'RESTORATION_STRUCTURE'
	| 'REEF_LANDMARK';
export type EntityStatus = 'ACTIVE' | 'MERGED' | 'RETIRED';
export type MatchMethod = 'APPEARANCE_ONLY' | 'LOCATION_ONLY' | 'COMBINED';
export type ProposalStatus = 'UNVERIFIED' | 'CONFIRMED' | 'REJECTED' | 'SUPERSEDED';
export type ObservationMatchStatus = 'UNMATCHED' | 'PROPOSED' | 'MATCHED' | 'NEW_ENTITY';
export type ContributionStatus =
	'OFFERED' | 'ACCEPTED' | 'DECLINED' | 'UNDER_REVIEW' | 'REVIEWED' | 'USED';

export const ENTITY_KIND_LABELS: Record<EntityKind, string> = {
	CORAL_COLONY: 'Coral colony',
	CORAL_PATCH: 'Coral patch',
	RESTORATION_COLONY: 'Restoration colony',
	RESTORATION_STRUCTURE: 'Restoration structure',
	REEF_LANDMARK: 'Reef landmark'
};

export const MATCH_METHOD_LABELS: Record<MatchMethod, string> = {
	APPEARANCE_ONLY: 'Appearance only',
	LOCATION_ONLY: 'Location only',
	COMBINED: 'Location + appearance'
};

export const CONDITION_FIELDS = [
	'apparent_growth',
	'possible_bleaching',
	'fragmentation',
	'partial_mortality',
	'possible_loss',
	'restoration_activity'
] as const;
export type ConditionField = (typeof CONDITION_FIELDS)[number];
export const CONDITION_LABELS: Record<ConditionField, string> = {
	apparent_growth: 'Apparent growth',
	possible_bleaching: 'Possible bleaching',
	fragmentation: 'Fragmentation',
	partial_mortality: 'Partial mortality',
	possible_loss: 'Possible loss',
	restoration_activity: 'Restoration activity'
};
export type ConditionNotes = Partial<Record<ConditionField, { flag: boolean; note?: string }>>;

export interface Project {
	id: string;
	org_id: string | null;
	slug: string | null;
	name: string;
	description: string | null;
	status: ProjectStatus;
	started_on: string | null;
	ended_on: string | null;
	visibility: Visibility;
	location_visibility: Visibility;
	accepts_contributions: boolean;
	entity_code_prefix: string;
	next_entity_number: number;
	next_plot_number: number;
	created_at: string;
	updated_at: string;
	version: number;
}

export interface DiveSite {
	id: string;
	org_id: string | null;
	name: string;
	country_code: string | null;
	region: string | null;
	latitude: number | null;
	longitude: number | null;
	location_precision_m: number | null;
	description: string | null;
	depth_min_m: number | null;
	depth_max_m: number | null;
	sensitive: boolean;
	visibility: Visibility;
	created_at: string;
	updated_at: string;
	version: number;
}

export interface MonitoringPlot {
	id: string;
	project_id: string;
	site_id: string | null;
	code: string;
	name: string | null;
	description: string | null;
	depth_min_m: number | null;
	depth_max_m: number | null;
	latitude: number | null;
	longitude: number | null;
	radius_m: number | null;
	landmarks: string[];
	visibility: Visibility;
	created_at: string;
	updated_at: string;
	version: number;
}

export interface Survey {
	id: string;
	project_id: string;
	plot_id: string | null;
	dive_id: string | null;
	surveyed_at: string | null;
	surveyor_user_id: string | null;
	method: string;
	notes: string | null;
	status: 'DRAFT' | 'SUBMITTED' | 'REVIEWED';
	visibility: Visibility;
	created_at: string;
	updated_at: string;
	version: number;
}

export interface ReefEntity {
	id: string;
	project_id: string;
	plot_id: string | null;
	code: string;
	kind: EntityKind;
	name: string | null;
	description: string | null;
	taxon_id: string | null;
	taxon_name: string | null;
	taxon_ranks: Record<string, string> | null;
	depth_m: number | null;
	landmarks: string[];
	first_observed_at: string | null;
	last_observed_at: string | null;
	reference_media_asset_id: string | null;
	reference_observation_id: string | null;
	status: EntityStatus;
	merged_into_entity_id: string | null;
	created_by_user_id: string | null;
	visibility: Visibility;
	created_at: string;
	updated_at: string;
	version: number;
	observation_count: number;
	thumbnail_path: string | null;
}

export interface Observation {
	id: string;
	survey_id: string | null;
	project_id: string | null;
	plot_id: string | null;
	dive_id: string | null;
	media_asset_id: string | null;
	encounter_id: string | null;
	video_track_id: string | null;
	entity_id: string | null;
	observed_at: string | null;
	time_s: number | null;
	depth_m: number | null;
	depth_source: 'MANUAL' | 'TELEMETRY' | null;
	taxon_name: string | null;
	taxon_ranks: Record<string, string> | null;
	condition: ConditionNotes;
	coverage_note: string | null;
	notes: string | null;
	landmarks: string[];
	thumbnail_path: string | null;
	embedding_path: string | null;
	shape_descriptor: string | null;
	match_status: ObservationMatchStatus;
	verification_state: VerificationState;
	visibility: Visibility;
	created_at: string;
	updated_at: string;
	version: number;
}

export interface MatchComponents {
	visual?: number | null;
	shape?: number | null;
	taxonomy?: number | null;
	plot?: number | null;
	depth?: number | null;
	landmark?: number | null;
}

export interface MatchProposal {
	id: string;
	observation_id: string;
	candidate_entity_id: string;
	rank: number;
	overall_score: number;
	components: MatchComponents;
	method: MatchMethod;
	status: ProposalStatus;
	decided_by_user_id: string | null;
	decided_at: string | null;
	decision_note: string | null;
	provenance: unknown;
	mock: boolean;
	job_id: string | null;
	created_at: string;
	updated_at: string;
	candidate_code: string | null;
	candidate_thumbnail_path: string | null;
}

export interface Contribution {
	id: string;
	dive_id: string;
	project_id: string;
	plot_id: string | null;
	site_id: string | null;
	user_id: string | null;
	status: ContributionStatus;
	reason: string | null;
	distance_m: number | null;
	consented_at: string | null;
	declined_at: string | null;
	observation_ids: string[];
	review_note: string | null;
	usage_note: string | null;
	created_at: string;
	updated_at: string;
	version: number;
	project_name: string | null;
}

export interface EntityHistory {
	entity: ReefEntity;
	observations: Observation[];
	links: MatchProposal[];
	reviews: {
		id: string;
		subject_id: string;
		from_state: string | null;
		to_state: string;
		rationale: string | null;
		reviewer_role: string | null;
		created_at: string;
	}[];
	events: {
		id: string;
		event_type: string;
		actor_type: string;
		details: unknown;
		created_at: string;
	}[];
}

export interface ProjectImpact {
	plots: number;
	surveys: number;
	entities: number;
	observations: number;
	repeat_observations: number;
	reviewed_observations: number;
	contributed_dives: number;
	plots_documented: number;
}
