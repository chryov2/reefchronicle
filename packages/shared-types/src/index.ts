/**
 * Review state of any AI-derived or user-entered scientific claim.
 * AI output always starts as AI_UNVERIFIED and is never silently promoted.
 * State changes are appended to review history; they never overwrite it.
 */
export const VERIFICATION_STATES = [
	'AI_UNVERIFIED',
	'USER_CONFIRMED',
	'COMMUNITY_REVIEWED',
	'EXPERT_VERIFIED',
	'REJECTED'
] as const;
export type VerificationState = (typeof VERIFICATION_STATES)[number];

/**
 * Who may see a record. Enforced server-side; clients only reflect it.
 * Sensitive reef/restoration coordinates must never become public automatically.
 */
export const VISIBILITY_LEVELS = [
	'PRIVATE',
	'ORGANIZATION_ONLY',
	'RESEARCH_ONLY',
	'PUBLIC_APPROXIMATE_LOCATION',
	'PUBLIC'
] as const;
export type Visibility = (typeof VISIBILITY_LEVELS)[number];

export const DEFAULT_VISIBILITY: Visibility = 'PRIVATE';

export const VISIBILITY_LABELS: Record<Visibility, string> = {
	PRIVATE: 'Private',
	ORGANIZATION_ONLY: 'Organization only',
	RESEARCH_ONLY: 'Research only',
	PUBLIC_APPROXIMATE_LOCATION: 'Public (approximate location)',
	PUBLIC: 'Public'
};

/** Where a dive-log field came from. Recorded per field (docs/architecture/domain-model.md). */
export const FIELD_SOURCES = [
	'MANUAL',
	'VIDEO_METADATA',
	'GPMF',
	'DIVE_COMPUTER_FIT',
	'DIVE_COMPUTER_UDDF',
	'CSV',
	'AI'
] as const;
export type FieldSource = (typeof FIELD_SOURCES)[number];

export const CURRENT_LEVELS = ['NONE', 'LIGHT', 'MODERATE', 'STRONG'] as const;
export type CurrentLevel = (typeof CURRENT_LEVELS)[number];

/** Version of the desktop ↔ AI worker NDJSON protocol (docs/ai/worker-protocol.md). */
export const WORKER_PROTOCOL_VERSION = 1;

/** Result of the worker `health` method, as forwarded by the Tauri `worker_health` command. */
export interface WorkerHealth {
	status: 'ok';
	worker_version: string;
	protocol_version: typeof WORKER_PROTOCOL_VERSION;
	python_version: string;
	/** True while the worker runs with mock adapters only (demonstration data). */
	mock: boolean;
	capabilities?: string[];
}

// ─── Local library records (desktop SQLite, mirrored by the Rust host) ──────────────────────

export interface Dive {
	id: string;
	owner_user_id: string | null;
	dive_number: number | null;
	started_at: string | null;
	timezone: string | null;
	site_id: string | null;
	site_name: string | null;
	surface_latitude: number | null;
	surface_longitude: number | null;
	location_source: string | null;
	duration_s: number | null;
	max_depth_m: number | null;
	avg_depth_m: number | null;
	water_temp_c: number | null;
	visibility_m: number | null;
	current: string | null;
	buddies: string[];
	divemaster: string | null;
	operator_name: string | null;
	operator_org_id: string | null;
	equipment: string[];
	notes: string | null;
	visibility: Visibility;
	created_at: string;
	updated_at: string;
	version: number;
	media_count: number;
}

/** Fields that may be changed. `null` clears a value; omitted fields stay unchanged. */
export interface DivePatch {
	dive_number?: number | null;
	started_at?: string | null;
	timezone?: string | null;
	site_id?: string | null;
	site_name?: string | null;
	surface_latitude?: number | null;
	surface_longitude?: number | null;
	location_source?: string | null;
	duration_s?: number | null;
	max_depth_m?: number | null;
	avg_depth_m?: number | null;
	water_temp_c?: number | null;
	visibility_m?: number | null;
	current?: string | null;
	buddies?: string[];
	divemaster?: string | null;
	operator_name?: string | null;
	equipment?: string[];
	notes?: string | null;
	visibility?: Visibility;
	source?: FieldSource;
	source_ref?: string;
}

export interface FieldProvenance {
	field: string;
	source: string;
	source_ref: string | null;
	recorded_at: string;
}

export type MediaKind = 'VIDEO' | 'IMAGE';
export type FileStatus = 'OK' | 'MISSING';
export type ImportStatus = 'IMPORTING' | 'HASHING' | 'READY' | 'DUPLICATE' | 'FAILED';
export type ProxyStatus = 'PENDING' | 'RUNNING' | 'READY' | 'FAILED' | 'SKIPPED';

export interface MediaAsset {
	id: string;
	owner_user_id: string | null;
	dive_id: string | null;
	kind: MediaKind;
	sha256: string | null;
	file_name: string;
	file_size_bytes: number;
	container: string | null;
	video_codec: string | null;
	audio_codec: string | null;
	width: number | null;
	height: number | null;
	fps_num: number | null;
	fps_den: number | null;
	duration_s: number | null;
	recorded_at: string | null;
	camera_make: string | null;
	camera_model: string | null;
	has_gpmf: boolean;
	gps_latitude: number | null;
	gps_longitude: number | null;
	source: string;
	source_ref: string | null;
	visibility: Visibility;
	share_thumbnail: boolean;
	share_clips: boolean;
	original_path: string;
	file_status: FileStatus;
	import_status: ImportStatus;
	duplicate_of: string | null;
	thumbnail_path: string | null;
	filmstrip_path: string | null;
	proxy_path: string | null;
	proxy_status: ProxyStatus;
	imported_at: string;
	created_at: string;
	updated_at: string;
	version: number;
}

export type JobStatus = 'QUEUED' | 'RUNNING' | 'SUCCEEDED' | 'FAILED' | 'CANCELLED';

export interface Job {
	id: string;
	kind: string;
	subject_type: string | null;
	subject_id: string | null;
	status: JobStatus;
	stage: string | null;
	progress: number;
	message: string | null;
	params: Record<string, unknown>;
	result: unknown;
	error: string | null;
	attempts: number;
	created_at: string;
	started_at: string | null;
	finished_at: string | null;
	updated_at: string;
}

export interface ProvenanceEvent {
	id: string;
	subject_type: string;
	subject_id: string;
	event_type: string;
	actor_type: 'USER' | 'MODEL' | 'SYSTEM';
	actor_id: string | null;
	model_family: string | null;
	model_version: string | null;
	parameters: unknown;
	source_media_asset_id: string | null;
	source_time_s: number | null;
	source_frame_index: number | null;
	confidence: number | null;
	details: unknown;
	created_at: string;
}

export interface FfmpegStatus {
	available: boolean;
	ffmpeg_path: string | null;
	ffprobe_path: string | null;
	version: string | null;
	hw_encoder: string | null;
	error: string | null;
}

export interface LibraryInfo {
	root: string;
	db_path: string;
	derived_dir: string;
	models_dir: string;
	ffmpeg: FfmpegStatus;
	dive_count: number;
	media_count: number;
	migrations: string[];
	running_jobs: number;
}

export interface ScannedFile {
	path: string;
	file_name: string;
	size_bytes: number;
	kind: MediaKind;
	already_imported: boolean;
}

export type ImportOutcomeStatus =
	'imported' | 'already_imported' | 'unsupported' | 'missing' | 'error';

export interface ImportOutcome {
	path: string;
	status: ImportOutcomeStatus;
	asset: MediaAsset | null;
	job_id: string | null;
	message: string | null;
}

// ─── Telemetry (dive computers, GoPro GPMF) ────────────────────────────────────────────────

export type TelemetrySource =
	'DIVE_COMPUTER_FIT' | 'DIVE_COMPUTER_UDDF' | 'CSV' | 'GPMF' | 'MANUAL';

/** One sample on a stream's own clock (`t_s` seconds from stream start). */
export interface TelemetrySample {
	t_s: number;
	depth_m?: number;
	temp_c?: number;
	lat?: number;
	lon?: number;
	pressure_bar?: number;
	heart_rate?: number;
	camera_temp_c?: number;
}

export interface TelemetryStreamRecord {
	id: string;
	dive_id: string | null;
	media_asset_id: string | null;
	source: TelemetrySource;
	format: string | null;
	device_make: string | null;
	device_model: string | null;
	file_name: string | null;
	sample_count: number;
	started_at: string | null;
	duration_s: number | null;
	max_depth_m: number | null;
	avg_depth_m: number | null;
	min_temp_c: number | null;
	max_temp_c: number | null;
	has_depth: boolean;
	has_temperature: boolean;
	has_gps: boolean;
	surface_latitude: number | null;
	surface_longitude: number | null;
	samples_path: string;
	warnings: string[];
	summary: unknown;
	created_at: string;
	updated_at: string;
	version: number;
}

/** telemetry_t = video_t + offset_s */
export interface TelemetryAlignment {
	media_asset_id: string;
	telemetry_stream_id: string;
	offset_s: number;
	method: 'AUTO_CLOCK' | 'MANUAL' | 'CAMERA';
	updated_at: string;
}

export interface TelemetryImportResult {
	stream: TelemetryStreamRecord;
	applied_fields: string[];
	skipped_fields: string[];
	aligned_media: TelemetryAlignment[];
	unaligned_media: string[];
}

/** A stream re-timed to one video's clock. */
export interface VideoTelemetryProfile {
	stream_id: string;
	source: TelemetrySource;
	offset_s: number;
	method: TelemetryAlignment['method'];
	samples: TelemetrySample[];
	covered_range: [number, number] | null;
}

export const TELEMETRY_SOURCE_LABELS: Record<TelemetrySource, string> = {
	DIVE_COMPUTER_FIT: 'Dive computer (FIT)',
	DIVE_COMPUTER_UDDF: 'Dive computer (UDDF)',
	CSV: 'CSV export',
	GPMF: 'GoPro camera telemetry',
	MANUAL: 'Manual'
};

/** Linear interpolation of a sorted sample series at `t`. */
export function sampleAt(samples: TelemetrySample[], t: number): TelemetrySample | null {
	if (samples.length === 0) return null;
	const first = samples[0]!;
	const last = samples[samples.length - 1]!;
	if (t <= first.t_s) return t >= first.t_s - 5 ? first : null;
	if (t >= last.t_s) return t <= last.t_s + 5 ? last : null;
	let lo = 0;
	let hi = samples.length - 1;
	while (hi - lo > 1) {
		const mid = (lo + hi) >> 1;
		if (samples[mid]!.t_s <= t) lo = mid;
		else hi = mid;
	}
	const a = samples[lo]!;
	const b = samples[hi]!;
	const span = b.t_s - a.t_s;
	const f = span > 0 ? (t - a.t_s) / span : 0;
	const lerp = (x?: number, y?: number) => (x != null && y != null ? x + (y - x) * f : (x ?? y));
	return {
		t_s: t,
		depth_m: lerp(a.depth_m, b.depth_m),
		temp_c: lerp(a.temp_c, b.temp_c),
		lat: lerp(a.lat, b.lat),
		lon: lerp(a.lon, b.lon)
	};
}

// ─── Local AI analysis (desktop) ───────────────────────────────────────────────────────────

export type EncounterKind = 'ANIMAL_SIGHTING' | 'REEF_FEATURE' | 'DIVER' | 'DEBRIS' | 'OTHER';
export type TrackOrigin = 'AUTO' | 'MANUAL' | 'CORRECTED';
export type TrackingQuality = 'GOOD' | 'UNCERTAIN' | 'LOST';
export type IdentificationSource = 'AI' | 'USER' | 'REVIEWER';
export const TAXONOMIC_RANKS = [
	'kingdom',
	'phylum',
	'class',
	'order',
	'family',
	'genus',
	'species'
] as const;
export type TaxonomicRank = (typeof TAXONOMIC_RANKS)[number];

export interface RankClaim {
	name: string;
	/** Uncalibrated model score in [0, 1] unless `Identification.calibrated`. */
	confidence: number;
}

export interface Identification {
	id: string;
	subject_type: 'ENCOUNTER' | 'TRACK' | 'OBSERVATION';
	subject_id: string;
	taxon_id: string | null;
	ranks: Partial<Record<TaxonomicRank, RankClaim>>;
	display_name: string;
	display_rank: TaxonomicRank | null;
	common_name: string | null;
	aphia_id: number | null;
	/** As sent by the worker (`services/ai-worker` `taxonomy.py`). */
	alternatives: {
		scientific_name: string;
		rank?: string | null;
		confidence?: number;
		common_name?: string | null;
		aphia_id?: number | null;
	}[];
	source: IdentificationSource;
	model_family: string | null;
	model_version: string | null;
	calibrated: boolean;
	verification_state: VerificationState;
	created_by_user_id: string | null;
	supersedes_id: string | null;
	rationale: string | null;
	is_current: boolean;
	created_at: string;
}

export interface Encounter {
	id: string;
	dive_id: string | null;
	media_asset_id: string;
	analysis_run_id: string | null;
	kind: EncounterKind;
	category: string;
	start_s: number;
	end_s: number;
	confidence: number | null;
	primary_track_id: string | null;
	thumbnail_path: string | null;
	seed_box: { t_s: number; box: [number, number, number, number]; score?: number } | null;
	notes: string | null;
	/** True when produced by mock adapters: demonstration data, not a real detection. */
	mock: boolean;
	verification_state: VerificationState;
	visibility: Visibility;
	passport_added_at: string | null;
	created_at: string;
	updated_at: string;
	version: number;
	/** AI condition suggestion for a hard-coral track; always unverified (ADR 0017). */
	condition_suggestion?: ConditionSuggestion | null;
	identification: Identification | null;
}

export interface ConditionSuggestionFlag {
	/** 0..1 probe score; not a calibrated probability. */
	score: number;
	/** True when the score passed the threshold. */
	flag: boolean;
	threshold: number;
}

export interface ConditionSuggestion {
	flags: { possible_bleaching?: ConditionSuggestionFlag };
	frames_used: number[];
	calibrated: boolean;
	mock: boolean;
	verification_state: 'AI_UNVERIFIED';
	probe_version?: string;
	provenance?: { condition_assessor?: { id: string; family: string; version: string | null } };
}

export interface VideoTrack {
	id: string;
	media_asset_id: string;
	analysis_run_id: string | null;
	encounter_id: string | null;
	category: string;
	start_s: number;
	end_s: number;
	frame_count: number;
	confidence: number | null;
	tracking_quality: TrackingQuality | null;
	origin: TrackOrigin;
	geometry_path: string;
	embedding_path: string | null;
	shape_descriptor: unknown;
	thumbnail_path: string | null;
	bbox_first: [number, number, number, number] | null;
	provenance: unknown;
	mock: boolean;
	verification_state: VerificationState;
	created_at: string;
}

/** One keyframe of a track; coordinates are normalized to the frame. */
export interface TrackFrame {
	t_s: number;
	frame_index?: number;
	bbox: [number, number, number, number];
	polygon?: [number, number][];
	rle?: { size: [number, number]; counts: number[] };
	score?: number;
	visible?: boolean;
}

export interface TrackGeometry {
	track_id: string;
	category: string;
	origin?: string;
	start_s: number;
	end_s: number;
	confidence?: number;
	tracking_quality?: TrackingQuality;
	frames: TrackFrame[];
	provenance?: unknown;
	mock?: boolean;
}

export interface Review {
	id: string;
	subject_type: string;
	subject_id: string;
	reviewer_user_id: string | null;
	reviewer_role: string | null;
	from_state: VerificationState | null;
	to_state: VerificationState;
	rationale: string | null;
	created_at: string;
}

export interface AnalysisRun {
	id: string;
	media_asset_id: string;
	job_id: string | null;
	kind: string;
	status: 'RUNNING' | 'SUCCEEDED' | 'FAILED' | 'CANCELLED';
	started_at: string | null;
	finished_at: string | null;
	model_manifest: unknown;
	mock: boolean;
	workspace_dir: string;
	analysis_path: string | null;
	detection_count: number;
	encounter_count: number;
	settings: unknown;
	timings: unknown;
	error: string | null;
	created_at: string;
	updated_at: string;
}

export interface WorkerStatus {
	running: boolean;
	command: string | null;
	last_error: string | null;
}

export const VERIFICATION_LABELS: Record<VerificationState, string> = {
	AI_UNVERIFIED: 'AI · unverified',
	USER_CONFIRMED: 'Confirmed by diver',
	COMMUNITY_REVIEWED: 'Community reviewed',
	EXPERT_VERIFIED: 'Expert verified',
	REJECTED: 'Rejected'
};

export const ENCOUNTER_KIND_LABELS: Record<EncounterKind, string> = {
	ANIMAL_SIGHTING: 'Animal',
	REEF_FEATURE: 'Reef',
	DIVER: 'Diver',
	DEBRIS: 'Debris',
	OTHER: 'Other'
};

/**
 * Interpolated geometry of a track at time `t` (presentation seconds). Returns null outside
 * the track or in a gap where the object was not visible. Polygons are only interpolated when
 * both neighbouring keyframes have the same vertex count; otherwise the nearer one is used.
 */
export function trackFrameAt(
	geometry: TrackGeometry,
	t: number,
	tolerance = 0.75
): TrackFrame | null {
	const frames = geometry.frames;
	if (frames.length === 0) return null;
	const first = frames[0]!;
	const last = frames[frames.length - 1]!;
	if (t < first.t_s - tolerance || t > last.t_s + tolerance) return null;
	if (t <= first.t_s) return first.visible === false ? null : first;
	if (t >= last.t_s) return last.visible === false ? null : last;
	let lo = 0;
	let hi = frames.length - 1;
	while (hi - lo > 1) {
		const mid = (lo + hi) >> 1;
		if (frames[mid]!.t_s <= t) lo = mid;
		else hi = mid;
	}
	const a = frames[lo]!;
	const b = frames[hi]!;
	if (a.visible === false && b.visible === false) return null;
	if (a.visible === false) return t - a.t_s > (b.t_s - a.t_s) / 2 ? b : null;
	if (b.visible === false) return t - a.t_s < (b.t_s - a.t_s) / 2 ? a : null;
	const span = b.t_s - a.t_s;
	if (span > tolerance * 4) return t - a.t_s < span / 2 ? a : b;
	const f = span > 0 ? (t - a.t_s) / span : 0;
	const lerp = (x: number, y: number) => x + (y - x) * f;
	const bbox: [number, number, number, number] = [
		lerp(a.bbox[0], b.bbox[0]),
		lerp(a.bbox[1], b.bbox[1]),
		lerp(a.bbox[2], b.bbox[2]),
		lerp(a.bbox[3], b.bbox[3])
	];
	let polygon = f < 0.5 ? a.polygon : b.polygon;
	if (a.polygon && b.polygon && a.polygon.length >= 3 && b.polygon.length >= 3) {
		polygon = morphPolygons(a.polygon, b.polygon, f);
	}
	return { t_s: t, bbox, polygon, score: a.score, visible: true };
}

/**
 * Blend two outlines of the same object. Keyframes have different vertex counts, so both are
 * resampled to `n` points evenly spaced along the outline, turned the same way round and
 * rotated to line up before blending. The outline then glides between keyframes.
 */
export function morphPolygons(
	a: [number, number][],
	b: [number, number][],
	f: number,
	n = 64
): [number, number][] {
	const ra = resamplePolygon(a, n);
	let rb = resamplePolygon(b, n);
	if (Math.sign(signedArea(ra)) !== Math.sign(signedArea(rb))) rb = rb.reverse();
	let best = 0;
	let bestCost = Infinity;
	for (let shift = 0; shift < n; shift++) {
		let cost = 0;
		for (let i = 0; i < n && cost < bestCost; i++) {
			const p = ra[i]!;
			const q = rb[(i + shift) % n]!;
			cost += (p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2;
		}
		if (cost < bestCost) {
			bestCost = cost;
			best = shift;
		}
	}
	return ra.map((p, i) => {
		const q = rb[(i + best) % n]!;
		return [p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f];
	});
}

/** `n` points evenly spaced along a closed outline, starting at its first vertex. */
export function resamplePolygon(poly: [number, number][], n: number): [number, number][] {
	const m = poly.length;
	const cum = [0];
	for (let i = 0; i < m; i++) {
		const p = poly[i]!;
		const q = poly[(i + 1) % m]!;
		cum.push(cum[i]! + Math.hypot(q[0] - p[0], q[1] - p[1]));
	}
	const total = cum[m]!;
	if (total <= 0) return Array.from({ length: n }, () => [poly[0]![0], poly[0]![1]]);
	const out: [number, number][] = [];
	let seg = 0;
	for (let k = 0; k < n; k++) {
		const d = (k / n) * total;
		while (seg < m - 1 && cum[seg + 1]! < d) seg++;
		const p = poly[seg]!;
		const q = poly[(seg + 1) % m]!;
		const len = cum[seg + 1]! - cum[seg]!;
		const u = len > 0 ? (d - cum[seg]!) / len : 0;
		out.push([p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u]);
	}
	return out;
}

function signedArea(poly: [number, number][]): number {
	let s = 0;
	for (let i = 0; i < poly.length; i++) {
		const p = poly[i]!;
		const q = poly[(i + 1) % poly.length]!;
		s += p[0] * q[1] - q[0] * p[1];
	}
	return s / 2;
}

// ─── Formatting helpers shared by all clients ───────────────────────────────────────────────

/** `mm:ss` or `h:mm:ss` from seconds. */
export function formatTimecode(seconds: number | null | undefined, withMillis = false): string {
	if (seconds == null || !Number.isFinite(seconds)) return '--:--';
	const s = Math.max(0, seconds);
	const h = Math.floor(s / 3600);
	const m = Math.floor((s % 3600) / 60);
	const sec = Math.floor(s % 60);
	const base =
		h > 0
			? `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`
			: `${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
	if (!withMillis) return base;
	const ms = Math.floor((s - Math.floor(s)) * 1000);
	return `${base}.${String(ms).padStart(3, '0')}`;
}

export function formatBytes(bytes: number | null | undefined): string {
	if (bytes == null || !Number.isFinite(bytes)) return '—';
	const units = ['B', 'KB', 'MB', 'GB', 'TB'];
	let v = bytes;
	let i = 0;
	while (v >= 1024 && i < units.length - 1) {
		v /= 1024;
		i++;
	}
	return `${v < 10 && i > 0 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

export function formatFps(num: number | null, den: number | null): string | null {
	if (!num || !den) return null;
	const fps = num / den;
	return Number.isInteger(fps) ? `${fps}` : fps.toFixed(2);
}

export * from './biology';
export * from './reef';
