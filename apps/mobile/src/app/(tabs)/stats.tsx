import { useMemo } from 'react';
import { View } from 'react-native';
import {
	Card,
	ErrorView,
	H1,
	H2,
	KV,
	Loading,
	Muted,
	Screen,
	StaleNotice,
	StatTile
} from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { formatDate, formatDepth, formatMinutes } from '@/lib/format';
import { q } from '@/lib/queries';
import { space } from '@/lib/theme';

export default function Stats() {
	const dives = useQuery('dives', q.myDives, { maxAgeMs: 60_000 });
	const passport = useQuery('passport', q.passport, { maxAgeMs: 60_000 });

	const stats = useMemo(() => {
		const list = dives.data ?? [];
		const bottom = list.reduce((n, d) => n + (d.duration_s ?? 0), 0);
		const depths = list.map((d) => d.max_depth_m).filter((x): x is number => x != null);
		const temps = list.map((d) => d.water_temp_c).filter((x): x is number => x != null);
		const sites = new Set(list.map((d) => d.site_name).filter(Boolean));
		const sorted = [...list].sort((a, b) => a.started_at.localeCompare(b.started_at));
		return {
			count: list.length,
			bottom,
			maxDepth: depths.length ? Math.max(...depths) : null,
			avgDepth: depths.length ? depths.reduce((a, b) => a + b, 0) / depths.length : null,
			withDepth: depths.length,
			coldest: temps.length ? Math.min(...temps) : null,
			sites: sites.size,
			first: sorted[0]?.started_at,
			last: sorted[sorted.length - 1]?.started_at
		};
	}, [dives.data]);

	const loading = (dives.loading && !dives.data) || (passport.loading && !passport.data);
	const refresh = () => Promise.all([dives.refetch(), passport.refetch()]).then(() => {});

	return (
		<Screen refreshing={dives.refreshing || passport.refreshing} onRefresh={refresh}>
			<H1>Statistics</H1>
			<Muted>
				Computed from the dives and sightings synced to your account. Nothing is estimated.
			</Muted>
			<View style={{ height: space.lg }} />
			{loading ? (
				<Loading />
			) : dives.error && !dives.data ? (
				<ErrorView message={dives.error} onRetry={refresh} />
			) : (
				<>
					{dives.stale ? <StaleNotice storedAt={dives.storedAt} /> : null}
					<View
						style={{
							flexDirection: 'row',
							flexWrap: 'wrap',
							gap: space.sm,
							marginBottom: space.md
						}}
					>
						<StatTile label="Dives" value={String(stats.count)} />
						<StatTile
							label="Bottom time"
							value={formatMinutes(stats.bottom)}
							hint={
								stats.count
									? `avg ${formatMinutes(stats.bottom / stats.count)}`
									: undefined
							}
						/>
						<StatTile
							label="Deepest"
							value={formatDepth(stats.maxDepth)}
							hint={
								stats.withDepth < stats.count
									? `${stats.count - stats.withDepth} dives without depth`
									: undefined
							}
						/>
						<StatTile
							label="Species / taxa"
							value={String(passport.data?.taxa ?? 0)}
							hint={
								passport.data ? `${passport.data.encounters} encounters` : undefined
							}
						/>
					</View>
					<Card>
						<H2>Details</H2>
						<KV label="Average max depth" value={formatDepth(stats.avgDepth)} />
						<KV
							label="Coldest water"
							value={stats.coldest != null ? `${stats.coldest.toFixed(1)} °C` : '—'}
						/>
						<KV label="Dive sites" value={String(stats.sites)} />
						<KV label="First dive" value={formatDate(stats.first)} />
						<KV label="Most recent dive" value={formatDate(stats.last)} />
						<KV
							label="Reviewed sightings"
							value={String(
								passport.data?.items.reduce(
									(n, p) => n + p.reviewed_encounters,
									0
								) ?? 0
							)}
						/>
					</Card>
				</>
			)}
		</Screen>
	);
}
