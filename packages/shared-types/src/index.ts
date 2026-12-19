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

/** Version of the desktop ↔ AI worker NDJSON protocol (docs/ai/worker-protocol.md). */
export const WORKER_PROTOCOL_VERSION = 1;

/** Result of the worker `health` method, as forwarded by the Tauri `worker_health` command. */
export interface WorkerHealth {
	status: 'ok';
	worker_version: string;
	protocol_version: typeof WORKER_PROTOCOL_VERSION;
	python_version: string;
	/** True while the worker has no real model adapters (Phase 0). */
	mock: boolean;
}
