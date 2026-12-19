import type { VerificationState } from './api';

export function formatTimecode(seconds?: number | null): string {
	if (seconds == null || !Number.isFinite(seconds)) return '--:--';
	const s = Math.max(0, Math.floor(seconds));
	const h = Math.floor(s / 3600);
	const m = Math.floor((s % 3600) / 60);
	const sec = s % 60;
	const mm = String(m).padStart(2, '0');
	const ss = String(sec).padStart(2, '0');
	return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function formatMinutes(seconds?: number | null): string {
	if (seconds == null) return '—';
	return `${Math.round(seconds / 60)} min`;
}

export function formatDate(iso?: string | null): string {
	if (!iso) return 'Date unknown';
	const d = new Date(iso);
	if (Number.isNaN(d.getTime())) return iso;
	return d.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

export function formatDateTime(iso?: string | null): string {
	if (!iso) return 'Unknown';
	const d = new Date(iso);
	return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
}

export function formatDepth(m?: number | null): string {
	return m == null ? '—' : `${m.toFixed(1)} m`;
}

export function formatTemp(c?: number | null): string {
	return c == null ? '—' : `${c.toFixed(1)} °C`;
}

export const VERIFICATION_LABELS: Record<VerificationState, string> = {
	AI_UNVERIFIED: 'AI · unverified',
	USER_CONFIRMED: 'Confirmed by diver',
	COMMUNITY_REVIEWED: 'Community reviewed',
	EXPERT_VERIFIED: 'Expert verified',
	REJECTED: 'Rejected'
};

export function titleCase(s?: string | null): string {
	if (!s) return '';
	return s
		.toLowerCase()
		.replace(/_/g, ' ')
		.replace(/\b\w/g, (c) => c.toUpperCase());
}

export function humanFact(field: string): string {
	return (
		{
			description: 'Description',
			distribution: 'Distribution',
			habitat: 'Habitat',
			depth_range: 'Depth range',
			lifespan: 'Lifespan',
			diet: 'Diet',
			behavior: 'Behavior',
			ecological_importance: 'Ecological importance',
			conservation_status: 'Conservation status',
			interesting_fact: 'Interesting fact'
		}[field] ?? titleCase(field)
	);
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
