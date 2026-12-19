import { Stack } from 'expo-router';
import { useTheme } from '../lib/theme';

/** Themed native stack used by every tab group. */
export function StackLayout() {
	const t = useTheme();
	return (
		<Stack
			screenOptions={{
				headerStyle: { backgroundColor: t.panel },
				headerTintColor: t.text,
				headerTitleStyle: { fontWeight: '600' },
				headerShadowVisible: false,
				contentStyle: { backgroundColor: t.bg }
			}}
		/>
	);
}
