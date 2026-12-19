import { call } from './client';

export interface SyncReport {
	queued: number;
	applied: number;
	conflicts: number;
	rejected: number;
	pulled: number;
	/** Pulled records applied locally (others' reviews, server-side edits). */
	merged?: number;
	thumbnails_uploaded: number;
	skipped: string[];
	errors: string[];
	finished_at: string;
}

export interface OutboxRow {
	id: string;
	entity_type: string;
	entity_id: string;
	base_version: number;
	status: string;
	attempts: number;
	last_error: string | null;
}

export interface SyncStatus {
	config: { api_url: string; issuer: string; client_id: string };
	signed_in: boolean;
	user: { id?: string; display_name?: string; email?: string } | null;
	selected_dives: string[];
	pending: number;
	failed: OutboxRow[];
	conflicts: number;
	synced_records: number;
	last_report: SyncReport | null;
	cursor: number;
}

export interface SyncConflict {
	id: string;
	entity_type: string;
	entity_id: string;
	local_payload: Record<string, unknown>;
	remote_payload: Record<string, unknown> | null;
	remote_version: number | null;
	detected_at: string;
}

export const syncStatus = () => call<SyncStatus>('sync_status');
export const syncSetConfig = (apiUrl?: string, issuer?: string) =>
	call<SyncStatus>('sync_set_config', { apiUrl: apiUrl ?? null, issuer: issuer ?? null });
export const syncLogin = (loginHint?: string) =>
	call<SyncStatus>('sync_login', { loginHint: loginHint ?? null });
export const syncLogout = () => call<SyncStatus>('sync_logout');
export const syncSelectDive = (diveId: string, selected: boolean) =>
	call<string[]>('sync_select_dive', { diveId, selected });
export const syncNow = () => call<SyncReport>('sync_now');
export const syncConflicts = () => call<SyncConflict[]>('sync_conflicts');
export const syncResolveConflict = (conflictId: string, resolution: 'KEEP_LOCAL' | 'KEEP_REMOTE') =>
	call<SyncConflict[]>('sync_resolve_conflict', { conflictId, resolution });
export const syncRetryFailed = () => call<number>('sync_retry_failed');
export const syncPreview = () =>
	call<{ counts: Record<string, number>; skipped: string[] }>('sync_preview');

/** A reef entity another project member shared; read-only, from the server. */
export interface SharedReefEntity {
	id: string;
	code: string | null;
	kind: string | null;
	status: string | null;
	project_id: string | null;
	label: string | null;
	owner_user_id: string | null;
	observation_count: number;
	last_observed_at: string | null;
	version: number;
	received_at: string;
}

export const syncSharedReefEntities = () => call<SharedReefEntity[]>('sync_shared_reef_entities');

export interface Membership {
	org_id: string;
	org_slug: string;
	org_name: string;
	role: string;
}

export const syncDiveOrg = (diveId: string) => call<string | null>('sync_dive_org', { diveId });
export const syncSetDiveOrg = (diveId: string, orgId: string | null) =>
	call<string | null>('sync_set_dive_org', { diveId, orgId });
export const syncMemberships = () => call<Membership[]>('sync_memberships');
