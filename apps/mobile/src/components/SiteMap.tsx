import { Platform, StyleSheet, Text, View } from 'react-native';
import type { Site } from '../lib/api';
import { radius, useTheme } from '../lib/theme';

export interface MapPin {
	id: string;
	title: string;
	latitude: number;
	longitude: number;
	approximate: boolean;
}

export function pinsFromSites(sites: Site[]): MapPin[] {
	return sites
		.filter((s) => s.latitude != null && s.longitude != null && s.location_precision !== 'NONE')
		.map((s) => ({
			id: s.id,
			title: s.name,
			latitude: s.latitude!,
			longitude: s.longitude!,
			approximate: s.location_precision === 'APPROXIMATE'
		}));
}

/**
 * Native map on iOS/Android (react-native-maps, needs a development build); on web and when
 * the native module is unavailable (Expo Go on some platforms), falls back to a textual list.
 */
export function SiteMap({
	pins,
	onSelect,
	height = 260
}: {
	pins: MapPin[];
	onSelect?: (id: string) => void;
	height?: number;
}) {
	const t = useTheme();
	if (pins.length === 0) {
		return (
			<View
				style={[styles.box, { height, backgroundColor: t.sunken, borderColor: t.border }]}
			>
				<Text style={{ color: t.muted }}>No sites with shareable coordinates.</Text>
			</View>
		);
	}
	const Native = loadNativeMap();
	if (Platform.OS === 'web' || !Native) {
		return (
			<View
				style={[
					styles.box,
					{
						backgroundColor: t.sunken,
						borderColor: t.border,
						padding: 12,
						alignItems: 'flex-start'
					}
				]}
			>
				<Text style={{ color: t.muted, fontSize: 12, marginBottom: 6 }}>
					Map view needs a development build; coordinates listed instead.
				</Text>
				{pins.map((p) => (
					<Text
						key={p.id}
						style={{ color: t.text, fontSize: 13 }}
						onPress={() => onSelect?.(p.id)}
					>
						• {p.title}: {p.latitude.toFixed(p.approximate ? 1 : 4)},{' '}
						{p.longitude.toFixed(p.approximate ? 1 : 4)}
						{p.approximate ? ' (approximate)' : ''}
					</Text>
				))}
			</View>
		);
	}
	const { MapView, Marker, Circle } = Native;
	const lat = pins.reduce((n, p) => n + p.latitude, 0) / pins.length;
	const lon = pins.reduce((n, p) => n + p.longitude, 0) / pins.length;
	const span = Math.max(
		0.2,
		...pins.map((p) => Math.abs(p.latitude - lat) * 2.5),
		...pins.map((p) => Math.abs(p.longitude - lon) * 2.5)
	);
	return (
		<View style={[styles.box, { height, borderColor: t.border, overflow: 'hidden' }]}>
			<MapView
				style={StyleSheet.absoluteFill}
				initialRegion={{
					latitude: lat,
					longitude: lon,
					latitudeDelta: span,
					longitudeDelta: span
				}}
				accessibilityLabel="Dive site map"
			>
				{pins.map((p) =>
					p.approximate ? (
						<Circle
							key={p.id}
							center={{ latitude: p.latitude, longitude: p.longitude }}
							radius={6000}
							strokeColor="#1f7fd1"
							fillColor="rgba(31,127,209,0.18)"
						/>
					) : (
						<Marker
							key={p.id}
							coordinate={{ latitude: p.latitude, longitude: p.longitude }}
							title={p.title}
							onPress={() => onSelect?.(p.id)}
						/>
					)
				)}
			</MapView>
		</View>
	);
}

type NativeMap = {
	MapView: React.ComponentType<Record<string, unknown>>;
	Marker: React.ComponentType<Record<string, unknown>>;
	Circle: React.ComponentType<Record<string, unknown>>;
};

function loadNativeMap(): NativeMap | null {
	if (Platform.OS === 'web') return null;
	try {
		// eslint-disable-next-line @typescript-eslint/no-require-imports
		const m = require('react-native-maps') as {
			default: NativeMap['MapView'];
			Marker: NativeMap['Marker'];
			Circle: NativeMap['Circle'];
		};
		return { MapView: m.default, Marker: m.Marker, Circle: m.Circle };
	} catch {
		return null;
	}
}

const styles = StyleSheet.create({
	box: {
		borderWidth: 1,
		borderRadius: radius.lg,
		alignItems: 'center',
		justifyContent: 'center',
		marginBottom: 12
	}
});
