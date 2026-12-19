import { StyleSheet, Text, View } from 'react-native';
import { useOnline } from '../hooks/useOnline';
import { useQueueReplay } from '../hooks/useMutation';
import { useTheme } from '../lib/theme';

/** Shows connectivity and the number of changes waiting to sync. */
export function OfflineBanner() {
	const online = useOnline();
	const t = useTheme();
	const { pending, lastResult } = useQueueReplay();
	if (online !== false && pending === 0 && !lastResult?.rejected) return null;
	const offline = online === false;
	return (
		<View
			style={[styles.bar, { backgroundColor: offline ? t.warning : t.tealSoft }]}
			accessibilityLiveRegion="polite"
		>
			<Text style={{ color: offline ? '#1b1300' : t.teal, fontSize: 12, fontWeight: '600' }}>
				{offline
					? `Offline — showing cached data${pending ? ` · ${pending} change${pending === 1 ? '' : 's'} will sync later` : ''}`
					: pending
						? `Syncing ${pending} queued change${pending === 1 ? '' : 's'}…`
						: `${lastResult?.rejected} queued change${lastResult?.rejected === 1 ? '' : 's'} could not be applied`}
			</Text>
		</View>
	);
}

const styles = StyleSheet.create({
	bar: { paddingHorizontal: 16, paddingVertical: 6, alignItems: 'center' }
});
