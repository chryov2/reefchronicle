import { convertFileSrc } from '@tauri-apps/api/core';
import type {
	Dive,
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
