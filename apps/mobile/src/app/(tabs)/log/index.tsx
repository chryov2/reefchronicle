import { Stack, useRouter } from 'expo-router';
import { useMemo, useState } from 'react';
import { StyleSheet, Text, TextInput, View } from 'react-native';
import {
	Badge,
	Card,
	EmptyState,
	ErrorView,
	H1,
	Loading,
	Muted,
	Screen,
	StaleNotice
} from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { formatDate, formatDepth, formatMinutes } from '@/lib/format';
import { q } from '@/lib/queries';
import { radius, space, useTheme } from '@/lib/theme';

export default function DiveLog() {
	const t = useTheme();
	const router = useRouter();
	const [search, setSearch] = useState('');
	const dives = useQuery('dives', q.myDives, { maxAgeMs: 60_000 });

	const filtered = useMemo(() => {
		const list = dives.data ?? [];
		const s = search.trim().toLowerCase();
		if (!s) return list;
		return list.filter(
			(d) =>
				(d.site_name ?? '').toLowerCase().includes(s) ||
				String(d.dive_number ?? '').includes(s) ||
				(d.notes ?? '').toLowerCase().includes(s) ||
				(d.buddies ?? []).some((b) => b.toLowerCase().includes(s))
		);
	}, [dives.data, search]);

	return (
		<>
			<Stack.Screen options={{ title: 'Dive log' }} />
			<Screen refreshing={dives.refreshing} onRefresh={dives.refetch}>
				<H1>Dive log</H1>
				<TextInput
					style={[
						styles.search,
						{ backgroundColor: t.panel, borderColor: t.border, color: t.text }
					]}
					placeholder="Search site, number, buddy…"
					placeholderTextColor={t.faint}
					value={search}
					onChangeText={setSearch}
					accessibilityLabel="Search dives"
					autoCorrect={false}
				/>
				{dives.stale ? <StaleNotice storedAt={dives.storedAt} /> : null}
				{dives.loading && !dives.data ? (
					<Loading label="Loading your dives…" />
				) : dives.error && !dives.data ? (
					<ErrorView message={dives.error} onRetry={dives.refetch} />
				) : filtered.length === 0 ? (
					<EmptyState
						title={search ? 'No dives match' : 'No dives synced yet'}
						description={
							search
								? 'Try a different site name or dive number.'
								: 'Log dives and import footage in ReefChronicle Desktop, then sync. They will appear here.'
						}
					/>
				) : (
					filtered.map((d) => (
						<Card
							key={d.id}
							onPress={() => router.push(`/(tabs)/log/${d.id}`)}
							accessibilityLabel={`Dive ${d.dive_number ?? ''} ${d.site_name ?? ''}`}
						>
							<View style={styles.rowBetween}>
								<Text style={[styles.title, { color: t.text }]} numberOfLines={1}>
									#{d.dive_number ?? '—'} · {d.site_name ?? 'Unnamed site'}
								</Text>
								{d.location_precision === 'APPROXIMATE' ? (
									<Badge>approx. location</Badge>
								) : null}
							</View>
							<Muted>{formatDate(d.started_at)}</Muted>
							<View style={[styles.rowBetween, { marginTop: space.sm }]}>
								<Muted small>↓ {formatDepth(d.max_depth_m)}</Muted>
								<Muted small>⏱ {formatMinutes(d.duration_s)}</Muted>
								<Muted small>
									🌡{' '}
									{d.water_temp_c != null
										? `${d.water_temp_c.toFixed(0)} °C`
										: '—'}
								</Muted>
							</View>
						</Card>
					))
				)}
			</Screen>
		</>
	);
}

const styles = StyleSheet.create({
	search: {
		borderWidth: 1,
		borderRadius: radius.md,
		padding: 10,
		marginBottom: space.md,
		minHeight: 44,
		fontSize: 15
	},
	rowBetween: {
		flexDirection: 'row',
		justifyContent: 'space-between',
		alignItems: 'center',
		gap: space.sm
	},
	title: { fontSize: 16, fontWeight: '600', flex: 1 }
});
