import { createApiClient, getHealth } from '@reefchronicle/api-client';
import { useEffect, useState } from 'react';
import { StyleSheet, Text, View } from 'react-native';

// Mobile is a passive companion: it shows processed dives and shared content, and never
// imports or processes full dive videos.
const apiBaseUrl = process.env.EXPO_PUBLIC_API_BASE_URL ?? 'http://localhost:8080';

type ApiStatus = { state: 'checking' } | { state: 'up'; version: string } | { state: 'down' };

export default function Index() {
	const [api, setApi] = useState<ApiStatus>({ state: 'checking' });

	useEffect(() => {
		let active = true;
		getHealth(createApiClient({ baseUrl: apiBaseUrl }))
			.then((health) => active && setApi({ state: 'up', version: health.version }))
			.catch(() => active && setApi({ state: 'down' }));
		return () => {
			active = false;
		};
	}, []);

	return (
		<View style={styles.container}>
			<Text style={styles.title}>ReefChronicle</Text>
			<Text>Your dive log and species passport will live here.</Text>
			<Text style={styles.status}>
				{api.state === 'checking' && 'Checking API…'}
				{api.state === 'up' && `API reachable (version ${api.version})`}
				{api.state === 'down' && `API unreachable at ${apiBaseUrl}`}
			</Text>
		</View>
	);
}

const styles = StyleSheet.create({
	container: {
		flex: 1,
		alignItems: 'center',
		justifyContent: 'center',
		gap: 8,
		padding: 16
	},
	title: {
		fontSize: 24,
		fontWeight: '600'
	},
	status: {
		marginTop: 16,
		opacity: 0.7
	}
});
