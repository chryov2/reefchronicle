import { useEvent } from 'expo';
import { Image } from 'expo-image';
import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { VideoView, useVideoPlayer } from 'expo-video';
import { useMemo, useState } from 'react';
import { Pressable, StyleSheet, Text, View, type LayoutChangeEvent } from 'react-native';
import { TrackOverlay, type OverlayMode, type OverlayTrack } from '@/components/TrackOverlay';
import {
	Badge,
	Button,
	Card,
	EmptyState,
	ErrorView,
	H1,
	Loading,
	Muted,
	Row,
	Screen,
	VerificationBadge
} from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { formatTimecode, titleCase } from '@/lib/format';
import { keyframesFromSummary } from '@/lib/overlay';
import { q } from '@/lib/queries';
import { palette, radius, space, useTheme } from '@/lib/theme';

const MODES: OverlayMode[] = ['outline', 'fill', 'bbox', 'none'];

function seekAndPlay(player: { currentTime: number; play: () => void }, t: number) {
	player.currentTime = t;
	player.play();
}

export default function MediaDetail() {
	const { id, encounter } = useLocalSearchParams<{ id: string; encounter?: string }>();
	const router = useRouter();
	const t = useTheme();
	const asset = useQuery(id ? `media:${id}` : null, (a) => q.mediaAsset(a, id!), {
		maxAgeMs: 60_000
	});
	const encounters = useQuery(
		id ? `media:${id}:encounters` : null,
		(a) => q.mediaEncounters(a, id!),
		{ maxAgeMs: 60_000 }
	);
	const tracks = useQuery(id ? `media:${id}:tracks` : null, (a) => q.mediaTracks(a, id!), {
		maxAgeMs: 60_000
	});
	const [selected, setSelected] = useState<string | null>(encounter ?? null);
	const [mode, setMode] = useState<OverlayMode>('outline');
	const [layout, setLayout] = useState({ width: 0, height: 0 });

	const a = asset.data;
	// Signed URLs are short-lived (cache briefly); only fetch what the owner chose to share.
	const wantsPreview = !!(a && (a.preview_key || a.share_clips));
	const wantsThumb = !!(a && (a.thumbnail_key || a.share_thumbnail));
	const preview = useQuery(
		wantsPreview ? `media:${a!.id}:preview-url` : null,
		(x) => q.derivativeUrl(x, a!.id, 'PREVIEW_CLIP'),
		{ maxAgeMs: 5 * 60_000 }
	);
	const thumb = useQuery(
		wantsThumb ? `media:${a!.id}:thumb-url` : null,
		(x) => q.derivativeUrl(x, a!.id, 'THUMBNAIL'),
		{ maxAgeMs: 5 * 60_000 }
	);
	const previewUrl = preview.data ?? null;
	const thumbUrl = thumb.data ?? null;
	const urlError = preview.error ?? thumb.error ?? null;

	const player = useVideoPlayer(previewUrl, (p) => {
		p.timeUpdateEventInterval = 0.1;
		p.loop = false;
	});
	const { currentTime } = useEvent(player, 'timeUpdate', {
		currentTime: 0,
		currentLiveTimestamp: null,
		currentOffsetFromLive: null,
		bufferedPosition: 0
	});
	const time = currentTime;

	const overlayTracks = useMemo<OverlayTrack[]>(() => {
		const encById = new Map((encounters.data ?? []).map((e) => [e.id, e]));
		return (tracks.data ?? [])
			.map((tr) => {
				const enc = tr.encounter_id ? encById.get(tr.encounter_id) : undefined;
				return {
					id: tr.id,
					label: titleCase(enc?.category ?? tr.category ?? 'object'),
					keyframes: keyframesFromSummary(tr),
					selected: !!selected && (tr.encounter_id === selected || tr.id === selected),
					color: tr.mock ? palette.amber500 : undefined
				};
			})
			.filter((tr) => tr.keyframes.length > 0);
	}, [tracks.data, encounters.data, selected]);

	const onLayout = (e: LayoutChangeEvent) =>
		setLayout({ width: e.nativeEvent.layout.width, height: e.nativeEvent.layout.height });

	const jumpTo = (encId: string, startS?: number) => {
		setSelected(encId);
		if (startS != null && previewUrl) seekAndPlay(player, startS);
	};

	return (
		<>
			<Stack.Screen options={{ title: a?.file_name ?? 'Media' }} />
			<Screen
				refreshing={asset.refreshing}
				onRefresh={() =>
					Promise.all([asset.refetch(), encounters.refetch(), tracks.refetch()]).then(
						() => {}
					)
				}
			>
				{asset.loading && !a ? (
					<Loading />
				) : asset.error && !a ? (
					<ErrorView message={asset.error} onRetry={asset.refetch} />
				) : a ? (
					<>
						<View
							style={[styles.stage, { backgroundColor: palette.navy950 }]}
							onLayout={onLayout}
						>
							{previewUrl ? (
								<VideoView
									player={player}
									style={StyleSheet.absoluteFill}
									contentFit="contain"
									nativeControls
								/>
							) : thumbUrl ? (
								<Image
									source={{ uri: thumbUrl }}
									style={StyleSheet.absoluteFill}
									contentFit="contain"
									accessibilityLabel={a.file_name}
								/>
							) : (
								<View style={styles.placeholder}>
									<Text style={{ color: palette.sand400, textAlign: 'center' }}>
										{urlError ??
											'No preview shared for this file. Enable thumbnail or clip sharing on the desktop.'}
									</Text>
								</View>
							)}
							{previewUrl || thumbUrl ? (
								<TrackOverlay
									tracks={overlayTracks}
									time={
										previewUrl
											? time
											: (overlayTracks[0]?.keyframes[0]?.t_s ?? 0)
									}
									viewWidth={layout.width}
									viewHeight={layout.height}
									videoWidth={a.width}
									videoHeight={a.height}
									mode={mode}
								/>
							) : null}
						</View>
						<Row style={{ marginBottom: space.md }}>
							<Muted small>Overlay:</Muted>
							{MODES.map((m) => (
								<Pressable
									key={m}
									onPress={() => setMode(m)}
									accessibilityRole="button"
									accessibilityState={{ selected: mode === m }}
									style={[
										styles.chip,
										{
											borderColor: t.border,
											backgroundColor: mode === m ? t.accentSoft : t.panel
										}
									]}
								>
									<Text
										style={{
											color: mode === m ? t.accent : t.muted,
											fontSize: 12,
											fontWeight: '600'
										}}
									>
										{m}
									</Text>
								</Pressable>
							))}
							<Muted small>{formatTimecode(time)}</Muted>
						</Row>
						{overlayTracks.some((tr) => tr.color === palette.amber500) ? (
							<Badge tone="warning">demonstration data (mock adapters)</Badge>
						) : null}

						<H1>{a.file_name}</H1>
						<Muted>
							{a.width && a.height ? `${a.width}×${a.height} · ` : ''}
							{a.duration_s != null ? `${formatTimecode(a.duration_s)} · ` : ''}
							{a.camera_make ?? ''} {a.camera_model ?? ''}
						</Muted>
						<Muted small>
							Overlays follow track keyframes synced to the API; the original video
							stays on the desktop.
						</Muted>
						<View style={{ height: space.md }} />

						{encounters.loading && !encounters.data ? (
							<Loading />
						) : (encounters.data ?? []).length === 0 ? (
							<EmptyState title="No encounters synced for this clip" />
						) : (
							(encounters.data ?? []).map((e) => (
								<Card
									key={e.id}
									onPress={() => jumpTo(e.id, e.start_s)}
									style={
										selected === e.id ? { borderColor: t.accent } : undefined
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
									</Muted>
									<View style={{ alignSelf: 'flex-start', marginTop: space.sm }}>
										<Button
											title="Details"
											kind="secondary"
											onPress={() =>
												router.push(`/(tabs)/media/encounter/${e.id}`)
											}
										/>
									</View>
								</Card>
							))
						)}
					</>
				) : null}
			</Screen>
		</>
	);
}

const styles = StyleSheet.create({
	stage: {
		aspectRatio: 16 / 9,
		borderRadius: radius.lg,
		overflow: 'hidden',
		marginBottom: space.md
	},
	placeholder: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: space.lg },
	between: {
		flexDirection: 'row',
		justifyContent: 'space-between',
		alignItems: 'center',
		gap: space.sm
	},
	chip: {
		borderWidth: 1,
		borderRadius: radius.pill,
		paddingHorizontal: 10,
		paddingVertical: 6,
		minHeight: 32,
		justifyContent: 'center'
	}
});
