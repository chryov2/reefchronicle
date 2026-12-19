import { Stack } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { SafeAreaProvider } from 'react-native-safe-area-context';
import { OfflineBanner } from '@/components/OfflineBanner';
import { AuthProvider } from '@/lib/auth';
import { useTheme } from '@/lib/theme';

function Shell() {
	const t = useTheme();
	return (
		<>
			<StatusBar style={t.dark ? 'light' : 'dark'} />
			<OfflineBanner />
			<Stack
				screenOptions={{
					headerStyle: { backgroundColor: t.panel },
					headerTintColor: t.text,
					headerTitleStyle: { fontWeight: '600' },
					contentStyle: { backgroundColor: t.bg }
				}}
			>
				<Stack.Screen name="index" options={{ headerShown: false }} />
				<Stack.Screen name="login" options={{ headerShown: false }} />
				<Stack.Screen name="(tabs)" options={{ headerShown: false }} />
			</Stack>
		</>
	);
}

export default function RootLayout() {
	return (
		<SafeAreaProvider>
			<AuthProvider>
				<Shell />
			</AuthProvider>
		</SafeAreaProvider>
	);
}
