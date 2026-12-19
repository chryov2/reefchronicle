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
import { formatDate, formatTimecode } from '@/lib/format';
import { q } from '@/lib/queries';
import { space, useTheme } from '@/lib/theme';

export default function MediaLibrary() {
	const t = useTheme();
	const router = useRouter();
	const media = useQuery('media', q.myMedia, { maxAgeMs: 60_000 });
	const shared = (media.data ?? []).filter(
		(m) => m.share_thumbnail || m.share_clips || m.thumbnail_key || m.preview_key
	);
	const metadataOnly = (media.data ?? []).length - shared.length;

	return (
		<>
			<Stack.Screen options={{ title: 'Media' }} />
			<Screen refreshing={media.refreshing} onRefresh={media.refetch}>
				<H1>Synced media</H1>
				<Muted>
					Thumbnails and short preview clips you allowed to sync. Full-resolution
					originals never leave your computer.
				</Muted>
				<View style={{ height: space.md }} />
				{media.stale ? <StaleNotice storedAt={media.storedAt} /> : null}
				{media.loading && !media.data ? (
					<Loading />
				) : media.error && !media.data ? (
					<ErrorView message={media.error} onRetry={media.refetch} />
				) : shared.length === 0 ? (
					<EmptyState
						title="No shared clips yet"
						description={
							metadataOnly > 0
								? `${metadataOnly} file${metadataOnly === 1 ? '' : 's'} synced metadata only. Enable thumbnail or clip sharing on the desktop to preview them here.`
								: 'Enable thumbnail or clip sharing for a video on the desktop and it will show up here.'
						}
					/>
				) : (
					shared.map((m) => (
						<Card
							key={m.id}
							onPress={() => router.push(`/(tabs)/media/${m.id}`)}
							accessibilityLabel={m.file_name}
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
								{formatDate(m.recorded_at)}
								{m.duration_s != null ? ` · ${formatTimecode(m.duration_s)}` : ''}
								{m.camera_make ? ` · ${m.camera_make}` : ''}
								{m.preview_key
									? ' · preview clip'
									: m.thumbnail_key
										? ' · thumbnail'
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
