import { Stack, useLocalSearchParams } from 'expo-router';
import { Linking, Text, View } from 'react-native';
import {
	Badge,
	Card,
	Divider,
	ErrorView,
	H1,
	H2,
	KV,
	Loading,
	Muted,
	Row,
	Screen
} from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { FACT_FIELDS, formatDate, humanFact, titleCase } from '@/lib/format';
import { q } from '@/lib/queries';
import { space, useTheme } from '@/lib/theme';

const RANKS = ['kingdom', 'phylum', 'class', 'order', 'family', 'genus', 'species'] as const;

export default function SpeciesDetail() {
	const { id } = useLocalSearchParams<{ id: string }>();
	const t = useTheme();
	const data = useQuery(id ? `taxon:${id}:facts` : null, (api) => q.taxonFacts(api, id!), {
		maxAgeMs: 24 * 3600_000
	});
	const taxon = data.data?.taxon;
	const facts = data.data?.facts ?? [];
	const byField = new Map(facts.map((f) => [f.field, f]));

	return (
		<>
			<Stack.Screen options={{ title: taxon?.scientific_name ?? 'Species' }} />
			<Screen refreshing={data.refreshing} onRefresh={data.refetch}>
				{data.loading && !data.data ? (
					<Loading />
				) : data.error && !data.data ? (
					<ErrorView message={data.error} onRetry={data.refetch} />
				) : taxon ? (
					<>
						<H1>
							<Text style={{ fontStyle: 'italic' }}>{taxon.scientific_name}</Text>
						</H1>
						<Row>
							{taxon.rank ? <Badge tone="accent">{taxon.rank}</Badge> : null}
							{taxon.status ? <Badge>{taxon.status}</Badge> : null}
							{taxon.aphia_id ? <Badge>WoRMS {taxon.aphia_id}</Badge> : null}
						</Row>
						{taxon.common_names?.length ? (
							<Muted>{taxon.common_names.map((c) => c.name).join(', ')}</Muted>
						) : (
							<Muted>No common name on record.</Muted>
						)}
						<View style={{ height: space.md }} />

						<Card>
							<H2>Classification</H2>
							{RANKS.map((r) => (
								<KV
									key={r}
									label={titleCase(r)}
									value={
										(taxon as Record<string, unknown>)[r]
											? String((taxon as Record<string, unknown>)[r])
											: 'unknown'
									}
								/>
							))}
							{taxon.authority ? (
								<KV label="Authority" value={taxon.authority} />
							) : null}
						</Card>

						<Card>
							<H2>Biology</H2>
							<Muted small>
								Every statement names its source. Fields without a sourced value are
								shown as unknown, never guessed.
							</Muted>
							<Divider />
							{FACT_FIELDS.map((field) => {
								const f = byField.get(field);
								return (
									<View key={field} style={{ marginBottom: space.md }}>
										<Text
											style={{
												color: t.muted,
												fontSize: 12,
												fontWeight: '700',
												textTransform: 'uppercase',
												letterSpacing: 0.5
											}}
										>
											{humanFact(field)}
										</Text>
										{f?.value_text ? (
											<>
												<Text style={{ color: t.text, lineHeight: 20 }}>
													{f.value_text}
												</Text>
												<Text
													style={{ color: t.accent, fontSize: 12 }}
													onPress={
														f.source_url
															? () =>
																	void Linking.openURL(
																		f.source_url!
																	)
															: undefined
													}
												>
													Source: {f.source_provider}
													{f.source_record_id
														? ` ${f.source_record_id}`
														: ''}
													{f.license ? ` · ${f.license}` : ''} · retrieved{' '}
													{formatDate(f.retrieved_at)}
												</Text>
											</>
										) : (
											<Text style={{ color: t.faint }}>UNKNOWN</Text>
										)}
									</View>
								);
							})}
						</Card>

						{data.data?.attribution?.length ? (
							<Card>
								<H2>Attribution</H2>
								{data.data.attribution.map((a, i) => (
									<Muted key={i} small>
										{a.provider}
										{a.credit ? ` — ${a.credit}` : ''}
										{a.license ? ` (${a.license})` : ''}
									</Muted>
								))}
							</Card>
						) : null}
					</>
				) : null}
			</Screen>
		</>
	);
}
