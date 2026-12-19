import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { Share, StyleSheet, Text, View } from 'react-native';
import {
	Badge,
	Button,
	Card,
	Divider,
	EmptyState,
	ErrorView,
	H1,
	H2,
	KV,
	Loading,
	Muted,
	Row,
	Screen,
	StaleNotice,
	VerificationBadge
} from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { useAuth } from '@/lib/auth';
import {
	formatDate,
	formatDateTime,
	formatDepth,
	formatMinutes,
	formatTemp,
	formatTimecode,
	titleCase
} from '@/lib/format';
import { q } from '@/lib/queries';
import { space, useTheme } from '@/lib/theme';

export default function DiveDetail() {
	const { id } = useLocalSearchParams<{ id: string }>();
	const router = useRouter();
	const t = useTheme();
	const { me } = useAuth();
	const dive = useQuery(id ? `dive:${id}` : null, (api) => q.dive(api, id!), {
		maxAgeMs: 60_000
	});
	const media = useQuery(id ? `dive:${id}:media` : null, (api) => q.diveMedia(api, id!), {
		maxAgeMs: 60_000
	});
	const encounters = useQuery(
		id ? `dive:${id}:encounters` : null,
		(api) => q.diveEncounters(api, id!),
		{ maxAgeMs: 60_000 }
	);
	const telemetry = useQuery(
		id ? `dive:${id}:telemetry` : null,
		(api) => q.diveTelemetry(api, id!),
		{ maxAgeMs: 300_000 }
	);

	const d = dive.data;
	const refresh = () =>
		Promise.all([
			dive.refetch(),
			media.refetch(),
			encounters.refetch(),
			telemetry.refetch()
		]).then(() => {});
	const isOwner = !!d && !!me && d.owner_user_id === me.id;

	const share = () => {
		if (!d) return;
		void Share.share({
			message: `Dive #${d.dive_number ?? ''} at ${d.site_name ?? 'an unnamed site'} on ${formatDate(d.started_at)} — ${formatDepth(d.max_depth_m)} max, ${formatMinutes(d.duration_s)}. Logged with ReefChronicle.`
		});
	};

	return (
		<>
			<Stack.Screen options={{ title: d ? `Dive #${d.dive_number ?? '—'}` : 'Dive' }} />
			<Screen refreshing={dive.refreshing} onRefresh={refresh}>
				{dive.loading && !d ? (
					<Loading />
				) : dive.error && !d ? (
					<ErrorView message={dive.error} onRetry={dive.refetch} />
				) : d ? (
					<>
						{dive.stale ? <StaleNotice storedAt={dive.storedAt} /> : null}
						<H1>{d.site_name ?? 'Unnamed site'}</H1>
						<Muted>
							{formatDateTime(d.started_at)} · {d.timezone}
						</Muted>
						<Row style={{ marginVertical: space.md }}>
							{isOwner ? (
								<Button
									title="Edit"
									kind="secondary"
									onPress={() => router.push(`/(tabs)/log/edit/${d.id}`)}
								/>
							) : null}
							<Button title="Share" kind="secondary" onPress={share} />
						</Row>

						<Card>
							<H2>Conditions</H2>
							<KV label="Maximum depth" value={formatDepth(d.max_depth_m)} />
							<KV label="Average depth" value={formatDepth(d.avg_depth_m)} />
							<KV label="Duration" value={formatMinutes(d.duration_s)} />
							<KV label="Water temperature" value={formatTemp(d.water_temp_c)} />
							<KV
								label="Visibility"
								value={d.visibility_m != null ? `${d.visibility_m} m` : '—'}
							/>
							<KV label="Current" value={d.current ? titleCase(d.current) : '—'} />
							<KV
								label="Surface position"
								value={
									d.surface_latitude != null && d.surface_longitude != null
										? `${d.surface_latitude.toFixed(d.location_precision === 'APPROXIMATE' ? 1 : 4)}, ${d.surface_longitude.toFixed(d.location_precision === 'APPROXIMATE' ? 1 : 4)}${d.location_precision === 'APPROXIMATE' ? ' (approx.)' : ''}`
										: 'Not recorded'
								}
							/>
							{d.field_provenance && Object.keys(d.field_provenance).length > 0 ? (
								<Muted small>
									Sources:{' '}
									{Object.entries(d.field_provenance)
										.map(
											([k, v]) =>
												`${k} ← ${titleCase(String((v as { source?: string }).source ?? 'manual'))}`
										)
										.join(' · ')}
								</Muted>
							) : null}
						</Card>

						<Card>
							<H2>People and gear</H2>
							<KV
								label="Buddies"
								value={d.buddies?.length ? d.buddies.join(', ') : '—'}
							/>
							<KV label="Divemaster" value={d.divemaster ?? '—'} />
							<KV label="Operator" value={d.operator_name ?? '—'} />
							<KV
								label="Equipment"
								value={d.equipment?.length ? d.equipment.join(', ') : '—'}
							/>
							{d.notes ? (
								<>
									<Divider />
									<Text style={{ color: t.text, lineHeight: 20 }}>{d.notes}</Text>
								</>
							) : null}
						</Card>

						<H2>Marine life ({encounters.data?.length ?? 0})</H2>
						{encounters.loading && !encounters.data ? (
							<Loading />
						) : (encounters.data ?? []).length === 0 ? (
							<EmptyState
								title="No sightings synced"
								description="Run the AI analysis on the desktop and sync the encounters you want to keep."
							/>
						) : (
							(encounters.data ?? []).map((e) => (
								<Card
									key={e.id}
									onPress={() =>
										router.push(
											`/(tabs)/media/${e.media_asset_id ?? ''}?encounter=${e.id}`
										)
									}
								>
									<View style={styles.between}>
										<Text style={{ color: t.text, fontWeight: '600', flex: 1 }}>
											{titleCase(e.category) || titleCase(e.kind)}
										</Text>
										<VerificationBadge state={e.verification_state} />
									</View>
									<Muted small>
										{formatTimecode(e.start_s)}–{formatTimecode(e.end_s)} ·{' '}
										{titleCase(e.kind)}
										{e.passport_added_at ? ' · in passport' : ''}
									</Muted>
								</Card>
							))
						)}

						<H2 style={{ marginTop: space.md }}>Footage ({media.data?.length ?? 0})</H2>
						{(media.data ?? []).length === 0 ? (
							<Muted>
								No shared clips or thumbnails for this dive. Originals always stay
								on the desktop.
							</Muted>
						) : (
							(media.data ?? []).map((m) => (
								<Card
									key={m.id}
									onPress={() => router.push(`/(tabs)/media/${m.id}`)}
								>
									<View style={styles.between}>
										<Text
											style={{ color: t.text, fontWeight: '600', flex: 1 }}
											numberOfLines={1}
										>
											{m.file_name}
										</Text>
										<Badge tone={m.kind === 'VIDEO' ? 'accent' : 'teal'}>
											{m.kind.toLowerCase()}
										</Badge>
									</View>
									<Muted small>
										{m.duration_s != null
											? `${formatTimecode(m.duration_s)} · `
											: ''}
										{m.width && m.height ? `${m.width}×${m.height} · ` : ''}
										{m.share_clips
											? 'preview shared'
											: m.share_thumbnail
												? 'thumbnail shared'
												: 'metadata only'}
									</Muted>
								</Card>
							))
						)}

						<H2 style={{ marginTop: space.md }}>Telemetry</H2>
						{(telemetry.data ?? []).length === 0 ? (
							<Muted>No dive-computer or camera telemetry synced.</Muted>
						) : (
							(telemetry.data ?? []).map((s) => {
								const depths = s.samples
									.map((x) => x.depth_m)
									.filter((x): x is number => x != null);
								const temps = s.samples
									.map((x) => x.temp_c)
									.filter((x): x is number => x != null);
								return (
									<Card key={s.id}>
										<Row>
											<Badge tone="accent">{titleCase(s.source)}</Badge>
											<Muted small>
												{[s.device_make, s.device_model]
													.filter(Boolean)
													.join(' ') || s.file_name}
											</Muted>
										</Row>
										<KV
											label="Samples"
											value={String(s.sample_count ?? s.samples.length)}
										/>
										<KV
											label="Max depth"
											value={
												depths.length
													? formatDepth(Math.max(...depths))
													: 'not recorded'
											}
										/>
										<KV
											label="Temperature"
											value={
												temps.length
													? `${Math.min(...temps).toFixed(1)}–${Math.max(...temps).toFixed(1)} °C`
													: 'not recorded'
											}
										/>
									</Card>
								);
							})
						)}
					</>
				) : null}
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
