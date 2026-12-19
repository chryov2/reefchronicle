import { Stack, useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, Text, TextInput, View } from 'react-native';
import { Badge, Card, EmptyState, ErrorView, H1, Loading, Muted, Screen } from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { q } from '@/lib/queries';
import { radius, space, useTheme } from '@/lib/theme';

export default function Species() {
	const t = useTheme();
	const router = useRouter();
	const [search, setSearch] = useState('');
	const taxa = useQuery(
		`taxa:${search.trim().toLowerCase()}`,
		(api) => q.taxa(api, search.trim()),
		{ maxAgeMs: 600_000 }
	);
	const list = taxa.data ?? [];

	return (
		<>
			<Stack.Screen options={{ title: 'Species explorer' }} />
			<Screen refreshing={taxa.refreshing} onRefresh={taxa.refetch}>
				<H1>Species explorer</H1>
				<Muted>
					Taxa known to ReefChronicle, with names and classification from WoRMS. Facts
					carry their source.
				</Muted>
				<TextInput
					style={[
						styles.search,
						{ backgroundColor: t.panel, borderColor: t.border, color: t.text }
					]}
					placeholder="Search scientific or common name…"
					placeholderTextColor={t.faint}
					value={search}
					onChangeText={setSearch}
					autoCapitalize="none"
					accessibilityLabel="Search species"
				/>
				{taxa.loading && !taxa.data ? (
					<Loading />
				) : taxa.error && !taxa.data ? (
					<ErrorView message={taxa.error} onRetry={taxa.refetch} />
				) : list.length === 0 ? (
					<EmptyState
						title="No taxa found"
						description="Taxa are cached when identifications are synced or resolved. Try another name."
					/>
				) : (
					list.map((x) => (
						<Card
							key={x.id}
							onPress={() => router.push(`/(tabs)/explore/species/${x.id}`)}
							accessibilityLabel={x.scientific_name}
						>
							<View style={styles.between}>
								<Text
									style={{
										color: t.text,
										fontWeight: '600',
										fontStyle: 'italic',
										flex: 1
									}}
								>
									{x.scientific_name}
								</Text>
								{x.rank ? <Badge>{x.rank}</Badge> : null}
							</View>
							<Muted small>
								{x.common_names?.[0]?.name ? `${x.common_names[0].name} · ` : ''}
								{[x.family, x.order, x.class].filter(Boolean).join(' › ') ||
									'classification pending'}
							</Muted>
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
		marginVertical: space.md,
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
