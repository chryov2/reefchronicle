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
