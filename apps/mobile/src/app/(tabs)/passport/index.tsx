import { Image } from 'expo-image';
import { Stack, useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, Text, TextInput, View } from 'react-native';
import {
	Badge,
	Button,
	Card,
	EmptyState,
	ErrorView,
	H1,
	H2,
	Loading,
	Muted,
	Row,
	Screen,
	StaleNotice,
	VerificationBadge
} from '@/components/Ui';
import { useInvalidate, useQuery } from '@/hooks/useQuery';
import { useMutation } from '@/hooks/useMutation';
import { unwrap, type BucketListItem } from '@/lib/api';
import { uuid } from '@/lib/cache';
import { formatDate } from '@/lib/format';
import { q } from '@/lib/queries';
import { radius, space, useTheme } from '@/lib/theme';

export default function PassportScreen() {
	const t = useTheme();
	const router = useRouter();
	const invalidate = useInvalidate();
	const passport = useQuery('passport', q.passport, { maxAgeMs: 60_000 });
	const bucket = useQuery('bucket', q.bucketList, { maxAgeMs: 60_000 });
	const [newItem, setNewItem] = useState('');
	const [tab, setTab] = useState<'seen' | 'bucket'>('seen');

	const add = useMutation<string, BucketListItem>(
		(api, label) =>
			unwrap(
				api.POST('/me/bucket-list', {
					body: {
						id: uuid(),
						label,
						visibility: 'PRIVATE',
						owner_user_id: '',
						version: 0
					} as never
				})
			) as Promise<BucketListItem>,
		(label) => ({
			method: 'POST',
			path: '/me/bucket-list',
			body: { id: uuid(), label, visibility: 'PRIVATE', version: 0 }
		})
	);
	const remove = useMutation<BucketListItem, void>(
		(api, item) =>
			unwrap(
				api.DELETE('/me/bucket-list/{id}', { params: { path: { id: item.id } } })
			) as Promise<void>,
		(item) => ({ method: 'DELETE', path: `/me/bucket-list/${item.id}` })
	);

	const onAdd = async () => {
		const label = newItem.trim();
		if (!label) return;
		await add.mutate(label);
		setNewItem('');
		await invalidate('bucket');
		await bucket.refetch();
	};
	const onRemove = async (item: BucketListItem) => {
		await remove.mutate(item);
		await invalidate('bucket');
		await bucket.refetch();
	};

	const items = passport.data?.items ?? [];
	const achieved = new Set(
		(bucket.data ?? []).filter((b) => b.achieved_at).map((b) => b.label.toLowerCase())
	);

	return (
		<>
			<Stack.Screen options={{ title: 'Marine Life Passport' }} />
			<Screen
				refreshing={passport.refreshing}
				onRefresh={() => Promise.all([passport.refetch(), bucket.refetch()]).then(() => {})}
			>
				<H1>Marine Life Passport</H1>
				{passport.data ? (
					<Muted>
						{passport.data.taxa} taxa · {passport.data.encounters} encounters ·{' '}
						{passport.data.dives} dives. AI identifications stay labelled until you or a
						reviewer confirm them.
					</Muted>
				) : null}
				<Row style={{ marginVertical: space.md }}>
					<Button
						title={`Seen (${items.length})`}
						kind={tab === 'seen' ? 'primary' : 'secondary'}
						onPress={() => setTab('seen')}
					/>
					<Button
						title={`Bucket list (${bucket.data?.length ?? 0})`}
						kind={tab === 'bucket' ? 'primary' : 'secondary'}
						onPress={() => setTab('bucket')}
					/>
				</Row>
				{passport.stale ? <StaleNotice storedAt={passport.storedAt} /> : null}

				{tab === 'seen' ? (
					passport.loading && !passport.data ? (
						<Loading />
					) : passport.error && !passport.data ? (
						<ErrorView message={passport.error} onRetry={passport.refetch} />
					) : items.length === 0 ? (
						<EmptyState
							title="No species yet"
							description="Add sightings to your passport from the desktop workstation; they sync here."
						/>
					) : (
						items.map((p) => (
							<Card
								key={p.latest_encounter_id}
								onPress={() =>
									router.push(`/(tabs)/media/encounter/${p.latest_encounter_id}`)
								}
							>
								<View style={styles.row}>
									{p.thumbnail_key ? (
										<Image
											source={{ uri: p.thumbnail_key }}
											style={styles.thumb}
											contentFit="cover"
											accessibilityLabel={p.display_name}
										/>
									) : (
										<View
											style={[
												styles.thumb,
												{
													backgroundColor: t.sunken,
													alignItems: 'center',
													justifyContent: 'center'
												}
											]}
										>
											<Text>🐠</Text>
										</View>
									)}
									<View style={{ flex: 1 }}>
										<Text
											style={{
												color: t.text,
												fontWeight: '600',
												fontStyle:
													p.display_rank === 'species' ||
													p.display_rank === 'genus'
														? 'italic'
														: 'normal'
											}}
										>
											{p.display_name}
										</Text>
										<Muted small>
											{p.encounters} encounter{p.encounters === 1 ? '' : 's'}{' '}
											· {p.dives} dive{p.dives === 1 ? '' : 's'}
										</Muted>
										<Muted small>
											First {formatDate(p.first_seen_at)} · last{' '}
											{formatDate(p.last_seen_at)}
										</Muted>
										{p.site_names.length ? (
											<Muted small>
												{p.site_names.slice(0, 3).join(', ')}
											</Muted>
										) : null}
									</View>
								</View>
								<Row style={{ marginTop: space.sm }}>
									<VerificationBadge state={p.best_verification} />
									{p.reviewed_encounters > 0 ? (
										<Badge tone="teal">{p.reviewed_encounters} reviewed</Badge>
									) : null}
									{achieved.has(p.display_name.toLowerCase()) ? (
										<Badge tone="success">bucket list ✓</Badge>
									) : null}
								</Row>
							</Card>
						))
					)
				) : (
					<>
						<Card>
							<H2>Add to bucket list</H2>
							<View style={{ flexDirection: 'row', gap: space.sm }}>
								<TextInput
									style={[
										styles.input,
										{
											backgroundColor: t.sunken,
											borderColor: t.border,
											color: t.text
										}
									]}
									placeholder="e.g. Manta ray, Hawksbill turtle"
									placeholderTextColor={t.faint}
									value={newItem}
									onChangeText={setNewItem}
									onSubmitEditing={() => void onAdd()}
									accessibilityLabel="Species to add"
								/>
								<Button
									title="Add"
									onPress={() => void onAdd()}
									busy={add.busy}
									disabled={!newItem.trim()}
								/>
							</View>
							{add.error ? <ErrorView message={add.error} /> : null}
						</Card>
						{bucket.loading && !bucket.data ? (
							<Loading />
						) : (bucket.data ?? []).length === 0 ? (
							<EmptyState
								title="Your bucket list is empty"
								description="Add the species you dream of meeting. They are ticked off when a confirmed sighting matches."
							/>
						) : (
							(bucket.data ?? []).map((b) => (
								<Card key={b.id}>
									<View style={styles.between}>
										<Text style={{ color: t.text, fontWeight: '600', flex: 1 }}>
											{b.label}
										</Text>
										{b.achieved_at ? (
											<Badge tone="success">
												seen {formatDate(b.achieved_at)}
											</Badge>
										) : (
											<Badge>not yet</Badge>
										)}
									</View>
									<View style={{ alignSelf: 'flex-start', marginTop: space.sm }}>
										<Button
											title="Remove"
											kind="danger"
											onPress={() => void onRemove(b)}
											busy={remove.busy}
										/>
									</View>
								</Card>
							))
						)}
					</>
				)}
			</Screen>
		</>
	);
}

const styles = StyleSheet.create({
	row: { flexDirection: 'row', gap: space.md, alignItems: 'center' },
	between: {
		flexDirection: 'row',
		justifyContent: 'space-between',
		alignItems: 'center',
		gap: space.sm
	},
	thumb: { width: 72, height: 54, borderRadius: radius.md },
	input: {
		flex: 1,
		borderWidth: 1,
		borderRadius: radius.md,
		padding: 10,
		minHeight: 44,
		fontSize: 15
	}
});
