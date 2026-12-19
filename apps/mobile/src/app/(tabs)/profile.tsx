import * as Sharing from 'expo-sharing';
import { Share, View } from 'react-native';
import {
	Badge,
	Button,
	Card,
	ErrorView,
	H1,
	H2,
	KV,
	Loading,
	Muted,
	Row,
	Screen,
	StatTile
} from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { useAuth } from '@/lib/auth';
import { API_BASE_URL, OIDC_ISSUER_URL } from '@/lib/config';
import { titleCase } from '@/lib/format';
import { q } from '@/lib/queries';
import { responseCache } from '@/lib/storage';
import { space } from '@/lib/theme';

export default function Profile() {
	const { me, signOut, refreshMe, error } = useAuth();
	const impact = useQuery('impact', q.impact, { maxAgeMs: 120_000 });

	const shareImpact = async () => {
		const i = impact.data;
		const message = i
			? `My ReefChronicle contributions: ${i.contributed_dives} dives, ${i.contributed_observations} observations, ${i.plots_documented} monitoring plots documented, ${i.reviewed_observations} reviewed by conservation partners.`
			: 'I log my dives and help monitor reefs with ReefChronicle.';
		if (await Sharing.isAvailableAsync().catch(() => false)) {
			await Share.share({ message });
		} else {
			await Share.share({ message });
		}
	};

	return (
		<Screen
			refreshing={impact.refreshing}
			onRefresh={() => Promise.all([impact.refetch(), refreshMe()]).then(() => {})}
		>
			<H1>{me?.display_name ?? 'Profile'}</H1>
			{me?.email ? <Muted>{me.email}</Muted> : null}
			{error ? <Muted small>Offline: showing cached identity.</Muted> : null}
			<View style={{ height: space.md }} />
			<Card>
				<H2>Memberships</H2>
				{me?.memberships?.length ? (
					me.memberships.map((m) => (
						<KV
							key={m.org_id}
							label={m.org_name}
							value={<Badge tone="teal">{titleCase(m.role)}</Badge>}
						/>
					))
				) : (
					<Muted>
						No organization memberships. Join a conservation project to contribute
						observations.
					</Muted>
				)}
			</Card>

			<H2>Conservation impact</H2>
			<Muted small>
				Counts come straight from reviewed records; nothing is extrapolated.
			</Muted>
			<View style={{ height: space.sm }} />
			{impact.loading && !impact.data ? (
				<Loading />
			) : impact.error && !impact.data ? (
				<ErrorView message={impact.error} onRetry={impact.refetch} />
			) : impact.data ? (
				<View
					style={{
						flexDirection: 'row',
						flexWrap: 'wrap',
						gap: space.sm,
						marginBottom: space.md
					}}
				>
					<StatTile
						label="Contributed dives"
						value={String(impact.data.contributed_dives)}
					/>
					<StatTile
						label="Observations"
						value={String(impact.data.contributed_observations)}
					/>
					<StatTile
						label="Plots documented"
						value={String(impact.data.plots_documented)}
					/>
					<StatTile
						label="Repeat observations"
						value={String(impact.data.repeat_observations)}
					/>
					<StatTile label="Reviewed" value={String(impact.data.reviewed_observations)} />
					<StatTile
						label="Used by partners"
						value={String(impact.data.observations_used_by_partners)}
					/>
				</View>
			) : null}
			<Row>
				<Button title="Share impact" kind="secondary" onPress={() => void shareImpact()} />
			</Row>

			<View style={{ height: space.xl }} />
			<Card>
				<H2>About this app</H2>
				<KV label="API" value={API_BASE_URL} />
				<KV label="Sign-in" value={OIDC_ISSUER_URL} />
				<Muted small>
					This companion never imports or processes dive video. Analysis runs on your
					desktop; only what you explicitly sync is shown here.
				</Muted>
			</Card>
			<Row>
				<Button
					title="Clear offline cache"
					kind="secondary"
					onPress={() => void responseCache.clear()}
				/>
				<Button title="Sign out" kind="danger" onPress={() => void signOut()} />
			</Row>
		</Screen>
	);
}
