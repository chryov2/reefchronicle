import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { Linking, Text, View } from 'react-native';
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
import { formatDate, titleCase } from '@/lib/format';
import { q } from '@/lib/queries';
import { space, useTheme } from '@/lib/theme';

export default function ProjectDetail() {
	const { id } = useLocalSearchParams<{ id: string }>();
	const t = useTheme();
	const router = useRouter();
	const project = useQuery(id ? `project:${id}` : null, (api) => q.project(api, id!), {
		maxAgeMs: 300_000
	});
	const impact = useQuery(
		id ? `project:${id}:impact` : null,
		(api) => q.projectImpact(api, id!),
		{ maxAgeMs: 120_000 }
	);
	const plots = useQuery(id ? `project:${id}:plots` : null, (api) => q.projectPlots(api, id!), {
		maxAgeMs: 300_000
	});
	const org = useQuery(
		project.data ? `org:${project.data.org_id}` : null,
		(api) => q.organization(api, project.data!.org_id),
		{ maxAgeMs: 600_000 }
	);
	const p = project.data;

	const openExternal = (url: string) => void Linking.openURL(url);

	return (
		<>
			<Stack.Screen options={{ title: p?.name ?? 'Project' }} />
			<Screen
				refreshing={project.refreshing}
				onRefresh={() =>
					Promise.all([project.refetch(), impact.refetch(), plots.refetch()]).then(
						() => {}
					)
				}
			>
				{project.loading && !p ? (
					<Loading />
				) : project.error && !p ? (
					<ErrorView message={project.error} onRetry={project.refetch} />
				) : p ? (
					<>
						<H1>{p.name}</H1>
						<Row>
							<Badge tone={p.status === 'ACTIVE' ? 'teal' : 'neutral'}>
								{titleCase(p.status)}
							</Badge>
							{p.accepts_contributions ? (
								<Badge tone="accent">accepts contributions</Badge>
							) : null}
						</Row>
						{org.data ? <Muted>Run by {org.data.name}</Muted> : null}
						{p.description ? (
							<Text style={{ color: t.text, lineHeight: 20, marginTop: space.sm }}>
								{p.description}
							</Text>
						) : null}
						<View style={{ height: space.md }} />

						<Card>
							<H2>Timeline</H2>
							<KV label="Started" value={formatDate(p.started_on)} />
							<KV
								label="Ended"
								value={p.ended_on ? formatDate(p.ended_on) : 'ongoing'}
							/>
							<KV
								label="Location sharing"
								value={
									p.location_visibility
										? titleCase(p.location_visibility)
										: 'per record'
								}
							/>
						</Card>

						<H2>Impact</H2>
						<Muted small>
							Counts of contributed and reviewed records. No extrapolated claims.
						</Muted>
						<View style={{ height: space.sm }} />
						{impact.data ? (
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
									label="Reviewed"
									value={String(impact.data.reviewed_observations)}
								/>
								{impact.data.contributors != null ? (
									<StatTile
										label="Contributors"
										value={String(impact.data.contributors)}
									/>
								) : null}
							</View>
						) : impact.error ? (
							<Muted small>
								Impact metrics are not available to you for this project.
							</Muted>
						) : (
							<Loading />
						)}

						<H2>Monitoring plots</H2>
						{plots.loading && !plots.data ? (
							<Loading />
						) : (plots.data ?? []).length === 0 ? (
							<Muted>
								No plots visible. Plot coordinates are only shared with project
								members.
							</Muted>
						) : (
							(plots.data ?? []).map((pl) => (
								<Card key={pl.id}>
									<Row>
										<Text
											style={{
												color: t.text,
												fontWeight: '700',
												fontFamily: 'Menlo'
											}}
										>
											{pl.code}
										</Text>
										<Text style={{ color: t.text }}>{pl.name}</Text>
									</Row>
									<Muted small>
										{pl.depth_min_m != null || pl.depth_max_m != null
											? `${pl.depth_min_m ?? '?'}–${pl.depth_max_m ?? '?'} m`
											: 'depth not set'}
										{pl.location_precision === 'NONE'
											? ' · location protected'
											: ''}
									</Muted>
								</Card>
							))
						)}

						<Row style={{ marginTop: space.md }}>
							<Button
								title="Reef entities"
								kind="secondary"
								onPress={() => router.push('/(tabs)/explore/reef')}
							/>
							{org.data?.donation_url ? (
								<Button
									title="Support this organization"
									onPress={() => openExternal(org.data!.donation_url!)}
								/>
							) : null}
							{org.data?.website_url ? (
								<Button
									title="Website"
									kind="secondary"
									onPress={() => openExternal(org.data!.website_url!)}
								/>
							) : null}
						</Row>
						{org.data?.donation_url ? (
							<Muted small>
								Donations open the organization&apos;s own fundraising page in your
								browser. ReefChronicle does not process payments.
							</Muted>
						) : null}
					</>
				) : null}
			</Screen>
		</>
	);
}
