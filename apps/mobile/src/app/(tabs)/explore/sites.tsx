import { Stack } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, Text, TextInput, View } from 'react-native';
import { SiteMap, pinsFromSites } from '@/components/SiteMap';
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
import { q } from '@/lib/queries';
import { radius, space, useTheme } from '@/lib/theme';

export default function Sites() {
	const t = useTheme();
	const [search, setSearch] = useState('');
	const [selected, setSelected] = useState<string | null>(null);
	const sites = useQuery(`sites:${search.trim()}`, (api) => q.sites(api, search.trim()), {
		maxAgeMs: 300_000
	});
	const list = sites.data ?? [];

	return (
		<>
			<Stack.Screen options={{ title: 'Dive sites' }} />
			<Screen refreshing={sites.refreshing} onRefresh={sites.refetch}>
				<H1>Dive sites</H1>
				<TextInput
					style={[
						styles.search,
						{ backgroundColor: t.panel, borderColor: t.border, color: t.text }
					]}
					placeholder="Search by name…"
					placeholderTextColor={t.faint}
					value={search}
					onChangeText={setSearch}
					accessibilityLabel="Search dive sites"
				/>
				<SiteMap pins={pinsFromSites(list)} onSelect={setSelected} />
				{sites.stale ? <StaleNotice storedAt={sites.storedAt} /> : null}
				{sites.loading && !sites.data ? (
					<Loading />
				) : sites.error && !sites.data ? (
					<ErrorView message={sites.error} onRetry={sites.refetch} />
				) : list.length === 0 ? (
					<EmptyState
						title="No sites found"
						description="Sites appear once dives are shared or organizations publish them."
					/>
				) : (
					list.map((s) => (
						<Card
							key={s.id}
							style={selected === s.id ? { borderColor: t.accent } : undefined}
							onPress={() => setSelected(s.id)}
						>
							<View style={styles.between}>
								<Text style={{ color: t.text, fontWeight: '600', flex: 1 }}>
									{s.name}
								</Text>
								{s.location_precision === 'APPROXIMATE' ? (
									<Badge tone="warning">approximate</Badge>
								) : s.location_precision === 'NONE' || s.latitude == null ? (
									<Badge>location withheld</Badge>
								) : (
									<Badge tone="teal">exact</Badge>
								)}
							</View>
							<Muted small>
								{[s.region, s.country_code].filter(Boolean).join(', ') ||
									'Region unknown'}
								{s.depth_min_m != null || s.depth_max_m != null
									? ` · ${s.depth_min_m ?? '?'}–${s.depth_max_m ?? '?'} m`
									: ''}
							</Muted>
							{s.description ? (
								<Text style={{ color: t.text, marginTop: 4, lineHeight: 19 }}>
									{s.description}
								</Text>
							) : null}
							{s.sensitive ? (
								<Muted small>Sensitive site: coordinates are protected.</Muted>
							) : null}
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
	between: {
		flexDirection: 'row',
		justifyContent: 'space-between',
		alignItems: 'center',
		gap: space.sm
	}
});
