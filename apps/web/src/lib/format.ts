/** Shared presentation helpers (pure; unit-tested). */

export type VerificationState =
	'AI_UNVERIFIED' | 'USER_CONFIRMED' | 'COMMUNITY_REVIEWED' | 'EXPERT_VERIFIED' | 'REJECTED';

export const VERIFICATION_META: Record<string, { label: string; cls: string; hint: string }> = {
	AI_UNVERIFIED: {
		label: 'AI, unverified',
		cls: 'badge-warning',
		hint: 'Proposed by a local model; not reviewed by a person.'
	},
	USER_CONFIRMED: {
		label: 'Confirmed by diver',
		cls: 'badge-info',
		hint: 'The diver confirmed or corrected this claim.'
	},
	COMMUNITY_REVIEWED: {
		label: 'Community reviewed',
		cls: 'badge-secondary',
		hint: 'Reviewed by other members.'
	},
	EXPERT_VERIFIED: {
		label: 'Expert verified',
		cls: 'badge-success',
		hint: 'Verified by a project reviewer or expert.'
	},
	REJECTED: { label: 'Rejected', cls: 'badge-error', hint: 'Reviewed and rejected.' }
};

export function verificationMeta(state: string | null | undefined) {
	return (
		VERIFICATION_META[state ?? ''] ?? {
			label: state ?? 'Unknown',
			cls: 'badge-ghost',
			hint: ''
		}
	);
}

export function formatDate(iso: string | null | undefined, opts: Intl.DateTimeFormatOptions = {}) {
	if (!iso) return 'Unknown date';
	const d = new Date(iso);
	if (Number.isNaN(d.getTime())) return 'Unknown date';
	return d.toLocaleDateString('en-GB', {
		year: 'numeric',
		month: 'short',
		day: 'numeric',
		...opts
	});
}

export function formatDateTime(iso: string | null | undefined) {
	return formatDate(iso, { hour: '2-digit', minute: '2-digit' });
}

export function formatTimecode(seconds: number | null | undefined): string {
	if (seconds == null || !Number.isFinite(seconds)) return '--:--';
	const s = Math.max(0, Math.floor(seconds));
	const h = Math.floor(s / 3600);
	const m = Math.floor((s % 3600) / 60);
	const sec = s % 60;
	const mm = String(m).padStart(2, '0');
	const ss = String(sec).padStart(2, '0');
	return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function formatDuration(seconds: number | null | undefined): string {
	if (seconds == null) return 'Unknown';
	const m = Math.round(seconds / 60);
	return m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m} min`;
}

export function formatDepth(m: number | null | undefined): string {
	return m == null ? 'Unknown' : `${m.toFixed(1)} m`;
}

export function formatTemp(c: number | null | undefined): string {
	return c == null ? 'Unknown' : `${c.toFixed(1)} °C`;
}

export function formatPercent(v: number | null | undefined): string {
	return v == null ? '—' : `${Math.round(v * 100)}%`;
}

export function formatBytes(bytes: number | null | undefined): string {
	if (bytes == null) return '—';
	const units = ['B', 'KB', 'MB', 'GB', 'TB'];
	let v = bytes;
	let i = 0;
	while (v >= 1024 && i < units.length - 1) {
		v /= 1024;
		i++;
	}
	return `${v < 10 && i > 0 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

export function titleCase(s: string | null | undefined): string {
	if (!s) return '';
	return s
		.toLowerCase()
		.split('_')
		.map((w) => w.charAt(0).toUpperCase() + w.slice(1))
		.join(' ');
}

/** "Public (approximate location)" etc. */
export const VISIBILITY_LABELS: Record<string, string> = {
	PRIVATE: 'Private',
	ORGANIZATION_ONLY: 'Organization only',
	RESEARCH_ONLY: 'Research only',
	PUBLIC_APPROXIMATE_LOCATION: 'Public, approximate location',
	PUBLIC: 'Public'
};

export const LOCATION_PRECISION_LABELS: Record<string, string> = {
	FULL: 'Exact position',
	APPROXIMATE: 'Approximate position (rounded to protect the site)',
	NONE: 'Position withheld'
};

/** Fact fields the knowledge system can hold; absent ones are UNKNOWN by rule. */
export const FACT_FIELDS: { key: string; label: string }[] = [
	{ key: 'description', label: 'Description' },
	{ key: 'distribution', label: 'Geographic distribution' },
	{ key: 'habitat', label: 'Habitat' },
	{ key: 'depth_range', label: 'Depth range' },
	{ key: 'lifespan', label: 'Lifespan' },
	{ key: 'diet', label: 'Diet' },
	{ key: 'behavior', label: 'Behavior' },
	{ key: 'ecological_importance', label: 'Ecological importance' },
	{ key: 'conservation_status', label: 'Conservation status' },
	{ key: 'interesting_fact', label: 'Interesting fact' }
];

export const CONDITION_FLAGS: { key: string; label: string }[] = [
	{ key: 'apparent_growth', label: 'Apparent growth' },
	{ key: 'possible_bleaching', label: 'Possible bleaching' },
	{ key: 'fragmentation', label: 'Fragmentation' },
	{ key: 'partial_mortality', label: 'Partial mortality' },
	{ key: 'possible_loss', label: 'Possible loss' },
	{ key: 'restoration_activity', label: 'Restoration activity' }
];

/** Most specific rank present in an identification's ranks map. */
export function rankSummary(
	ranks: Record<string, { name?: string; confidence?: number } | undefined> | null | undefined
): { rank: string; name: string; confidence?: number }[] {
	const order = ['kingdom', 'phylum', 'class', 'order', 'family', 'genus', 'species'];
	if (!ranks) return [];
	return order
		.filter((r) => ranks[r]?.name)
		.map((r) => ({ rank: r, name: ranks[r]!.name!, confidence: ranks[r]!.confidence }));
}
