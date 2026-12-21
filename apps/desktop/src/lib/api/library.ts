import { convertFileSrc } from '@tauri-apps/api/core';
import type { ColorLevels } from '$lib/colorCorrection';
import type {
	AnalysisRun,
	Dive,
	Encounter,
	Identification,
	Review,
	TrackGeometry,
	VideoTrack,
	WorkerStatus,
	TelemetryAlignment,
	TelemetryImportResult,
	TelemetrySample,
	TelemetryStreamRecord,
	VideoTelemetryProfile,
	DivePatch,
	FfmpegStatus,
	FieldProvenance,
	ImportOutcome,
	Job,
	LibraryInfo,
	MediaAsset,
	ProvenanceEvent,
	ScannedFile
} from '@reefchronicle/shared-types';
import { call } from './client';

// ── Library ────────────────────────────────────────────────────────────────
export const libraryInfo = () => call<LibraryInfo>('library_info');
export const relocateFfmpeg = () => call<FfmpegStatus>('relocate_ffmpeg');
export const scanFolder = (path: string) => call<ScannedFile[]>('scan_folder', { path });
export const importMedia = (paths: string[], diveId: string | null) =>
	call<ImportOutcome[]>('import_media', { request: { paths, dive_id: diveId } });
export const getSettings = () => call<Record<string, unknown>>('get_settings');
export const setSetting = (key: string, value: unknown) =>
	call<void>('set_setting', { key, value });

// ── Dives ──────────────────────────────────────────────────────────────────
export const listDives = () => call<Dive[]>('list_dives');
export const getDive = (id: string) => call<Dive>('get_dive', { id });
export const createDive = (patch: DivePatch = {}) => call<Dive>('create_dive', { patch });
export const updateDive = (id: string, patch: DivePatch) =>
	call<Dive>('update_dive', { id, patch });
export const deleteDive = (id: string) => call<void>('delete_dive', { id });
export const diveProvenance = (id: string) => call<FieldProvenance[]>('dive_provenance', { id });

// ── Media ──────────────────────────────────────────────────────────────────
export const listMedia = (diveId?: string | null) =>
	call<MediaAsset[]>('list_media', { diveId: diveId ?? null });
export const getMedia = (id: string) => call<MediaAsset>('get_media', { id });
export const mediaProbe = (id: string) => call<unknown>('media_probe', { id });
export const mediaProvenance = (id: string) => call<ProvenanceEvent[]>('media_provenance', { id });
export const assignMediaDive = (id: string, diveId: string | null) =>
	call<MediaAsset>('assign_media_dive', { id, diveId });
export const setMediaSharing = (
	id: string,
	opts: { visibility?: string; share_thumbnail?: boolean; share_clips?: boolean }
) =>
	call<MediaAsset>('set_media_sharing', {
		id,
		visibility: opts.visibility ?? null,
		shareThumbnail: opts.share_thumbnail ?? null,
		shareClips: opts.share_clips ?? null
	});
export const removeMedia = (id: string) => call<void>('remove_media', { id });
export const relinkMedia = (id: string, newPath: string) =>
	call<{ asset: MediaAsset; size_matches: boolean }>('relink_media', { id, newPath });
export const verifyMediaFiles = () =>
	call<{ id: string; original_path: string; file_status: string }[]>('verify_media_files');
export const regenerateMedia = (id: string, force = true) =>
	call<string>('regenerate_media', { id, force });
export const keepDuplicateMedia = (id: string) => call<MediaAsset>('keep_duplicate_media', { id });

// ── Jobs ───────────────────────────────────────────────────────────────────
export const listJobs = (limit = 100) => call<Job[]>('list_jobs', { limit });
export const jobsForSubject = (subjectType: string, subjectId: string) =>
	call<Job[]>('jobs_for_subject', { subjectType, subjectId });
export const cancelJob = (id: string) => call<Job>('cancel_job', { id });
export const retryJob = (id: string) => call<Job>('retry_job', { id });
export const clearFinishedJobs = () => call<number>('clear_finished_jobs');

// ── Telemetry ──────────────────────────────────────────────────────────────
export const importTelemetryFile = (diveId: string, path: string, overwrite = false) =>
	call<TelemetryImportResult>('import_telemetry_file', { diveId, path, overwrite });
export const extractVideoTelemetry = (mediaId: string) =>
	call<TelemetryImportResult | null>('extract_video_telemetry', { mediaId });
export const listTelemetry = (diveId: string) =>
	call<TelemetryStreamRecord[]>('list_telemetry', { diveId });
export const telemetryProfile = (streamId: string, maxHz = 1) =>
	call<TelemetrySample[]>('telemetry_profile', { streamId, maxHz });
export const mediaTelemetry = (mediaId: string, maxHz = 1) =>
	call<VideoTelemetryProfile[]>('media_telemetry', { mediaId, maxHz });
export const setTelemetryAlignment = (mediaId: string, streamId: string, offsetS: number) =>
	call<TelemetryAlignment>('set_telemetry_alignment', { mediaId, streamId, offsetS });
export const suggestTelemetryAlignment = (mediaId: string, streamId: string) =>
	call<number | null>('suggest_telemetry_alignment', { mediaId, streamId });
export const applyTelemetryToDive = (streamId: string, overwrite: boolean) =>
	call<[string[], string[]]>('apply_telemetry_to_dive', { streamId, overwrite });
export const deleteTelemetry = (streamId: string) => call<void>('delete_telemetry', { streamId });

// ── AI worker and analysis ────────────────────────────────────────────────
export const workerStatus = () => call<WorkerStatus>('worker_status');
export const workerHealthLive = () => call<Record<string, unknown>>('worker_health_live');
export const workerHardware = () => call<Record<string, unknown>>('worker_hardware');
export const workerModels = () =>
	call<{ models: Record<string, unknown>[]; models_dir: string }>('worker_models');
export const workerAdapters = () => call<Record<string, unknown>>('worker_adapters');
export const workerRestart = () => call<WorkerStatus>('worker_restart');
export const installModel = (modelId: string) => call<string>('install_model', { modelId });
export const analyzeMedia = (request: {
	media_id: string;
	categories?: string[];
	start_s?: number;
	end_s?: number;
	sample_fps?: number;
	max_tracks?: number;
}) => call<string>('analyze_media', { request });
/** Per-moment colour levels for the player's "clear water" view (numbers only). */
export const mediaColorLevels = (id: string) => call<ColorLevels[]>('media_color_levels', { id });
export interface MediaNote {
	id: string;
	media_asset_id: string;
	t_s: number;
	text: string;
	created_at: string;
	updated_at: string;
}
/** A box the user drew on one frame, saved as a user-confirmed encounter (no AI). */
export const markFrame = (request: {
	media_id: string;
	t_s: number;
	bbox: [number, number, number, number];
	category: string;
}) => call<Encounter>('mark_frame', { request });
export const listMediaNotes = (mediaId: string) =>
	call<MediaNote[]>('list_media_notes', { mediaId });
export const addMediaNote = (mediaId: string, tS: number, text: string) =>
	call<MediaNote>('add_media_note', { mediaId, tS, text });
export const updateMediaNote = (id: string, text: string) =>
	call<MediaNote>('update_media_note', { id, text });
export const deleteMediaNote = (id: string) => call<void>('delete_media_note', { id });
export const trackObject = (request: {
	media_id: string;
	t_s: number;
	point?: [number, number];
	bbox?: [number, number, number, number];
	category?: string;
	start_s?: number;
	end_s?: number;
}) => call<string>('track_object', { request });
export const analysisRuns = (mediaId: string) => call<AnalysisRun[]>('analysis_runs', { mediaId });
export const listEncounters = (mediaId: string) =>
	call<Encounter[]>('list_encounters', { mediaId });
export const diveEncounters = (diveId: string) => call<Encounter[]>('dive_encounters', { diveId });
export const getEncounter = (id: string) => call<Encounter>('get_encounter', { id });
export const listTracks = (mediaId: string) => call<VideoTrack[]>('list_tracks', { mediaId });
export const trackGeometry = (trackId: string) =>
	call<TrackGeometry>('track_geometry', { trackId });
export const reviewIdentification = (request: {
	encounter_id: string;
	action: 'confirm' | 'reject' | 'correct';
	display_name?: string;
	display_rank?: string;
	ranks?: unknown;
	common_name?: string;
	aphia_id?: number;
	rationale?: string;
	reviewer_role?: string;
}) => call<Encounter>('review_identification', { request });
/** An unreviewed encounter of the same video that looks like another (appearance similarity). */
export interface LookAlike {
	encounter: Encounter;
	similarity: number;
}
export const findLookalikes = (encounterId: string) =>
	call<LookAlike[]>('find_lookalikes', { encounterId });
export const applyIdentification = (fromId: string, toIds: string[], reviewerRole?: string) =>
	call<Encounter[]>('apply_identification', {
		fromId,
		toIds,
		reviewerRole: reviewerRole ?? null
	});
export const identificationHistory = (encounterId: string) =>
	call<Identification[]>('identification_history', { encounterId });
export const encounterReviews = (encounterId: string) =>
	call<Review[]>('encounter_reviews', { encounterId });
export const setEncounterNotes = (id: string, notes: string | null) =>
	call<Encounter>('set_encounter_notes', { id, notes });
export const setEncounterPassport = (id: string, added: boolean) =>
	call<Encounter>('set_encounter_passport', { id, added });
export const deleteEncounter = (id: string) => call<void>('delete_encounter', { id });
export const reclassifyEncounter = (id: string, kind: string, rationale?: string) =>
	call<Encounter>('reclassify_encounter', { id, kind, rationale: rationale ?? null });
export const getDetectionCategories = () => call<string[]>('get_detection_categories');
export const setDetectionCategories = (categories: string[]) =>
	call<string[]>('set_detection_categories', { categories });

/** URL the webview may load for a local file (thumbnails, proxies, originals). */
export function fileUrl(path: string | null | undefined): string | null {
	if (!path) return null;
	try {
		return convertFileSrc(path);
	} catch {
		return null;
	}
}

/** Best playable source: proxy when ready, otherwise the original (WebKit decodes most MP4/MOV). */
export function playbackSource(asset: MediaAsset): { url: string | null; isProxy: boolean } {
	if (asset.proxy_status === 'READY' && asset.proxy_path) {
		return { url: fileUrl(asset.proxy_path), isProxy: true };
	}
	if (asset.file_status === 'MISSING') return { url: null, isProxy: false };
	return { url: fileUrl(asset.original_path), isProxy: false };
}

export interface WorkerBundleStatus {
	bundled: boolean;
	installed: boolean;
	ml_installed: boolean;
	update_available: boolean;
	bundled_version: string | null;
	installed_version: string | null;
	env_dir: string;
}
/** Null when the app was not built with the packaged worker (development builds). */
export const workerBundleStatus = () => call<WorkerBundleStatus | null>('worker_bundle_status');
export const workerSetup = (ml: boolean) => call<Job>('worker_setup', { ml });
