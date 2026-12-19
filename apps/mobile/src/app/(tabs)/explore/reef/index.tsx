import { Stack, useRouter } from 'expo-router';
import { StyleSheet, Text, View } from 'react-native';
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
import { formatDate, titleCase } from '@/lib/format';
import { q } from '@/lib/queries';
import { space, useTheme } from '@/lib/theme';

export default function Reef() {
	const t = useTheme();
	const router = useRouter();
	const entities = useQuery('reef-entities', (api) => q.reefEntities(api), { maxAgeMs: 300_000 });
	const list = entities.data ?? [];

	return (
		<>
			<Stack.Screen options={{ title: 'Reef explorer' }} />
			<Screen refreshing={entities.refreshing} onRefresh={entities.refetch}>
				<H1>Reef explorer</H1>
				<Muted>
					Persistent reef entities: coral colonies, patches, restoration structures and
					landmarks observed across surveys. Each has an immutable identity and a readable
					code.
				</Muted>
				<View style={{ height: space.md }} />
				{entities.stale ? <StaleNotice storedAt={entities.storedAt} /> : null}
				{entities.loading && !entities.data ? (
					<Loading />
				) : entities.error && !entities.data ? (
					<ErrorView message={entities.error} onRetry={entities.refetch} />
				) : list.length === 0 ? (
					<EmptyState
						title="No reef entities visible"
						description="Entities become visible when a project you belong to records them or publishes them."
					/>
				) : (
					list.map((e) => (
						<Card
							key={e.id}
							onPress={() => router.push(`/(tabs)/explore/reef/${e.id}`)}
							accessibilityLabel={e.code}
						>
							<View style={styles.between}>
								<Text
									style={{
										color: t.text,
										fontWeight: '700',
										fontFamily: 'Menlo',
										flex: 1
									}}
								>
									{e.code}
								</Text>
								<Badge tone={e.status === 'ACTIVE' ? 'teal' : 'neutral'}>
									{e.status.toLowerCase()}
								</Badge>
							</View>
							<Text style={{ color: t.text }}>{e.name ?? titleCase(e.kind)}</Text>
							<Muted small>
								{titleCase(e.kind)}
								{e.depth_m != null ? ` · ${e.depth_m.toFixed(1)} m` : ''}
								{e.first_observed_at
									? ` · first seen ${formatDate(e.first_observed_at)}`
									: ''}
							</Muted>
						</Card>
					))
				)}
			</Screen>
		</>
	);
}

const styles = StyleSheet.create({
	between: {
		flexDirection: 'row',
		justifyContent: 'space-between',
		alignItems: 'center',
		gap: space.sm
	}
});
