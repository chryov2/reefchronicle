import { Stack, useRouter } from 'expo-router';
import { Text } from 'react-native';
import { Card, H1, Muted, Screen } from '@/components/Ui';
import { space, useTheme } from '@/lib/theme';

const SECTIONS = [
	{
		href: '/(tabs)/explore/sites',
		title: 'Dive sites',
		glyph: '📍',
		text: 'Browse sites on a map. Sensitive reef locations are only shown approximately or not at all.'
	},
	{
		href: '/(tabs)/explore/species',
		title: 'Species explorer',
		glyph: '🐠',
		text: 'Marine life with biology sourced from WoRMS and OBIS. Unknown stays unknown.'
	},
	{
		href: '/(tabs)/explore/reef',
		title: 'Reef explorer',
		glyph: '🪸',
		text: 'Persistent coral colonies and structures (COR-0027) with their observation history.'
	},
	{
		href: '/(tabs)/explore/projects',
		title: 'Conservation projects',
		glyph: '🌊',
		text: 'Monitoring programmes you can contribute dives to, and how observations are used.'
	}
] as const;

export default function Explore() {
	const router = useRouter();
	const t = useTheme();
	return (
		<>
			<Stack.Screen options={{ title: 'Explore' }} />
			<Screen>
				<H1>Explore</H1>
				<Muted>
					Shared knowledge from the ReefChronicle community and its conservation partners.
				</Muted>
				<Text style={{ height: space.md }} />
				{SECTIONS.map((s) => (
					<Card
						key={s.href}
						onPress={() => router.push(s.href)}
						accessibilityLabel={s.title}
					>
						<Text style={{ fontSize: 22, marginBottom: 4 }}>{s.glyph}</Text>
						<Text style={{ color: t.text, fontWeight: '600', fontSize: 16 }}>
							{s.title}
						</Text>
						<Muted small>{s.text}</Muted>
					</Card>
				))}
			</Screen>
		</>
	);
}
