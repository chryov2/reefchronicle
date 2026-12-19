import { Redirect } from 'expo-router';
import { StyleSheet, Text, View } from 'react-native';
import { Body, Button, ErrorView, Muted, Screen } from '@/components/Ui';
import { useAuth } from '@/lib/auth';
import { API_BASE_URL, OIDC_ISSUER_URL } from '@/lib/config';
import { palette, radius, space, useTheme } from '@/lib/theme';

export default function Login() {
	const { status, signIn, canSignIn, error } = useAuth();
	const t = useTheme();
	if (status === 'signedIn') return <Redirect href="/(tabs)/log" />;
	return (
		<Screen scroll={false} style={{ justifyContent: 'center' }}>
			<View style={[styles.hero, { backgroundColor: palette.navy900 }]}>
				<View style={styles.logo} />
				<Text style={styles.title}>ReefChronicle</Text>
				<Text style={styles.tagline}>
					Your dives, your species passport and the reefs they help monitor.
				</Text>
			</View>
			<View style={{ gap: space.md }}>
				<Body>
					Sign in with your ReefChronicle account. Dive footage is processed on your
					computer; this app shows what you chose to sync and never uploads video.
				</Body>
				{error ? <ErrorView message={error} /> : null}
				<Button
					title="Sign in"
					onPress={() => void signIn()}
					disabled={!canSignIn}
					busy={status === 'loading'}
				/>
				{!canSignIn ? (
					<Muted small>Contacting the sign-in service at {OIDC_ISSUER_URL}…</Muted>
				) : null}
				<Muted small>API: {API_BASE_URL}</Muted>
			</View>
			<View style={{ height: 1, backgroundColor: t.border, marginVertical: space.xl }} />
			<Muted small>
				Original videos stay on your computer. Locations of sensitive reefs are never shown
				publicly.
			</Muted>
		</Screen>
	);
}

const styles = StyleSheet.create({
	hero: {
		borderRadius: radius.lg,
		padding: space.xl,
		marginBottom: space.xl,
		alignItems: 'flex-start'
	},
	logo: {
		width: 40,
		height: 40,
		borderRadius: 12,
		backgroundColor: palette.teal400,
		marginBottom: space.md
	},
	title: { color: '#fff', fontSize: 28, fontWeight: '700', letterSpacing: -0.5 },
	tagline: { color: palette.seafoam300, marginTop: 6, lineHeight: 20 }
});
