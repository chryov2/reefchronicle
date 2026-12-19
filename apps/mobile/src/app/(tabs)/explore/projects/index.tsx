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

export default function Projects() {
	const t = useTheme();
	const router = useRouter();
	const projects = useQuery('projects', q.projects, { maxAgeMs: 300_000 });
	const list = projects.data ?? [];

	return (
		<>
			<Stack.Screen options={{ title: 'Conservation projects' }} />
			<Screen refreshing={projects.refreshing} onRefresh={projects.refetch}>
				<H1>Conservation projects</H1>
				<Muted>
					Reef-monitoring programmes run by organizations. Contributing a dive always
					requires your explicit consent.
				</Muted>
				<View style={{ height: space.md }} />
				{projects.stale ? <StaleNotice storedAt={projects.storedAt} /> : null}
				{projects.loading && !projects.data ? (
					<Loading />
				) : projects.error && !projects.data ? (
					<ErrorView message={projects.error} onRetry={projects.refetch} />
				) : list.length === 0 ? (
					<EmptyState
						title="No projects visible"
						description="Public projects and those of your organizations appear here."
					/>
				) : (
					list.map((p) => (
						<Card
							key={p.id}
							onPress={() => router.push(`/(tabs)/explore/projects/${p.id}`)}
							accessibilityLabel={p.name}
						>
							<View style={styles.between}>
								<Text style={{ color: t.text, fontWeight: '600', flex: 1 }}>
									{p.name}
								</Text>
								<Badge tone={p.status === 'ACTIVE' ? 'teal' : 'neutral'}>
									{titleCase(p.status)}
								</Badge>
							</View>
							{p.description ? <Muted small>{p.description}</Muted> : null}
							<Muted small>
								{p.started_on ? `Since ${formatDate(p.started_on)}` : ''}
								{p.accepts_contributions ? ' · accepts contributions' : ''}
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
