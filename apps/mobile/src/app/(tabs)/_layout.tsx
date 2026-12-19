import { Redirect, Tabs } from 'expo-router';
import { Text, type ColorValue } from 'react-native';
import { Loading, Screen } from '@/components/Ui';
import { useAuth } from '@/lib/auth';
import { useTheme } from '@/lib/theme';

function Icon({ glyph, color }: { glyph: string; color: ColorValue }) {
	return <Text style={{ fontSize: 18, color }}>{glyph}</Text>;
}

export default function TabsLayout() {
	const { status } = useAuth();
	const t = useTheme();
	if (status === 'loading') {
		return (
			<Screen scroll={false} style={{ justifyContent: 'center' }}>
				<Loading />
			</Screen>
		);
	}
	if (status === 'signedOut') return <Redirect href="/login" />;
	return (
		<Tabs
			screenOptions={{
				headerShown: false,
				tabBarActiveTintColor: t.accent,
				tabBarInactiveTintColor: t.faint,
				tabBarStyle: {
					backgroundColor: t.panel,
					borderTopColor: t.border,
					height: 60,
					paddingBottom: 6
				},
				tabBarLabelStyle: { fontSize: 11, fontWeight: '600' }
			}}
		>
			<Tabs.Screen
				name="log"
				options={{
					title: 'Log',
					tabBarIcon: ({ color }) => <Icon glyph="🤿" color={color} />
				}}
			/>
			<Tabs.Screen
				name="stats"
				options={{
					title: 'Stats',
					tabBarIcon: ({ color }) => <Icon glyph="📈" color={color} />
				}}
			/>
			<Tabs.Screen
				name="passport"
				options={{
					title: 'Passport',
					tabBarIcon: ({ color }) => <Icon glyph="🐢" color={color} />
				}}
			/>
			<Tabs.Screen
				name="explore"
				options={{
					title: 'Explore',
					tabBarIcon: ({ color }) => <Icon glyph="🗺️" color={color} />
				}}
			/>
			<Tabs.Screen
				name="media"
				options={{
					title: 'Media',
					tabBarIcon: ({ color }) => <Icon glyph="🎬" color={color} />
				}}
			/>
			<Tabs.Screen
				name="profile"
				options={{
					title: 'Profile',
					tabBarIcon: ({ color }) => <Icon glyph="👤" color={color} />
				}}
			/>
		</Tabs>
	);
}
