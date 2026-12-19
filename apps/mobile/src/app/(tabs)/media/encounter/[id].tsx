import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { Share, Text, View } from 'react-native';
import {
	Badge,
	Button,
	Card,
	Divider,
	ErrorView,
	H1,
	H2,
	KV,
	Loading,
	Muted,
	Row,
	Screen,
	VerificationBadge
} from '@/components/Ui';
import { useInvalidate, useQuery } from '@/hooks/useQuery';
import { useMutation } from '@/hooks/useMutation';
import { unwrap, type Encounter } from '@/lib/api';
import { formatDateTime, formatTimecode, titleCase } from '@/lib/format';
import { q } from '@/lib/queries';
import { space, useTheme } from '@/lib/theme';

const RANKS = ['kingdom', 'phylum', 'class', 'order', 'family', 'genus', 'species'] as const;

export default function EncounterDetail() {
	const { id } = useLocalSearchParams<{ id: string }>();
	const router = useRouter();
	const t = useTheme();
	const invalidate = useInvalidate();
	const enc = useQuery(id ? `encounter:${id}` : null, (api) => q.encounter(api, id!), {
		maxAgeMs: 60_000
	});
	const idents = useQuery(
		id ? `encounter:${id}:idents` : null,
		(api) => q.encounterIdentifications(api, id!),
		{ maxAgeMs: 60_000 }
	);

	const passport = useMutation<{ e: Encounter; add: boolean }, Encounter>(
		(api, { e, add }) =>
			unwrap(
				add
					? api.POST('/encounters/{id}/passport', { params: { path: { id: e.id } } })
					: api.DELETE('/encounters/{id}/passport', { params: { path: { id: e.id } } })
			) as Promise<Encounter>,
		({ e, add }) => ({ method: add ? 'POST' : 'DELETE', path: `/encounters/${e.id}/passport` })
	);

	const toggle = async (e: Encounter) => {
		await passport.mutate({ e, add: !e.passport_added_at });
		await invalidate('encounter');
		await invalidate('passport');
		await enc.refetch();
	};

	const e = enc.data;
	const history = idents.data ?? [];
	const current = history[0];

	return (
		<>
			<Stack.Screen
				options={{ title: e ? titleCase(e.category) || 'Encounter' : 'Encounter' }}
			/>
			<Screen
				refreshing={enc.refreshing}
				onRefresh={() => Promise.all([enc.refetch(), idents.refetch()]).then(() => {})}
			>
				{enc.loading && !e ? (
					<Loading />
				) : enc.error && !e ? (
					<ErrorView message={enc.error} onRetry={enc.refetch} />
				) : e ? (
					<>
						<H1>{current?.display_name ?? titleCase(e.category) ?? 'Unidentified'}</H1>
						<Row>
							<VerificationBadge state={e.verification_state} />
							<Badge>{titleCase(e.kind)}</Badge>
							{current?.source === 'AI' ? (
								<Badge tone="warning">AI proposal</Badge>
							) : null}
						</Row>
						<Muted>
							{formatTimecode(e.start_s)}–{formatTimecode(e.end_s)} in the clip
						</Muted>
						<Row style={{ marginVertical: space.md }}>
							<Button
								title={
									e.passport_added_at ? 'Remove from passport' : 'Add to passport'
								}
								kind={e.passport_added_at ? 'secondary' : 'primary'}
								onPress={() => void toggle(e)}
								busy={passport.busy}
							/>
							{e.media_asset_id ? (
								<Button
									title="Watch"
									kind="secondary"
									onPress={() =>
										router.push(
											`/(tabs)/media/${e.media_asset_id}?encounter=${e.id}`
										)
									}
								/>
							) : null}
							<Button
								title="Share"
								kind="secondary"
								onPress={() =>
									void Share.share({
										message: `${current?.display_name ?? titleCase(e.category)} spotted at ${formatTimecode(e.start_s)} — identification ${e.verification_state.replace('_', ' ').toLowerCase()} (ReefChronicle).`
									})
								}
							/>
						</Row>
						{passport.error ? <ErrorView message={passport.error} /> : null}

						<Card>
							<H2>Identification</H2>
							{!current ? (
								<Muted>
									No identification has been proposed for this encounter.
								</Muted>
							) : (
								<>
									<Muted small>
										Most specific confident rank:{' '}
										{current.display_rank ?? 'unknown'} · source{' '}
										{current.source}
										{current.source === 'AI'
											? ' · model similarity scores, not calibrated probabilities'
											: ''}
									</Muted>
									<Divider />
									{RANKS.map((r) => {
										const v = current.ranks?.[r];
										return (
											<KV
												key={r}
												label={titleCase(r)}
												value={
													v ? (
														<Text
															style={{ color: t.text, fontSize: 13 }}
														>
															{v.name}{' '}
															<Text style={{ color: t.muted }}>
																({Math.round(v.confidence * 100)}%)
															</Text>
														</Text>
													) : (
														<Text
															style={{ color: t.faint, fontSize: 13 }}
														>
															—
														</Text>
													)
												}
											/>
										);
									})}
									{current.taxon_id ? (
										<View
											style={{ alignSelf: 'flex-start', marginTop: space.sm }}
										>
											<Button
												title="Species information"
												kind="secondary"
												onPress={() =>
													router.push(
														`/(tabs)/explore/species/${current.taxon_id}`
													)
												}
											/>
										</View>
									) : null}
								</>
							)}
						</Card>

						{history.length > 1 ? (
							<Card>
								<H2>Identification history</H2>
								<Muted small>
									Append-only: corrections never erase earlier proposals.
								</Muted>
								{history.map((h) => (
									<View key={h.id} style={{ paddingVertical: 6 }}>
										<Row>
											<Text style={{ color: t.text, fontWeight: '600' }}>
												{h.display_name}
											</Text>
											<Badge>{h.source}</Badge>
											<VerificationBadge state={h.verification_state} />
										</Row>
										<Muted small>{formatDateTime(h.created_at)}</Muted>
									</View>
								))}
							</Card>
						) : null}

						{e.notes ? (
							<Card>
								<H2>Notes</H2>
								<Text style={{ color: t.text, lineHeight: 20 }}>{e.notes}</Text>
							</Card>
						) : null}
					</>
				) : null}
			</Screen>
		</>
	);
}
