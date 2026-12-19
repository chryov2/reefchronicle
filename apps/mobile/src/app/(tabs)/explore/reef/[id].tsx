import { Stack, useLocalSearchParams } from 'expo-router';
import { Text, View } from 'react-native';
import {
	Badge,
	Card,
	Divider,
	ErrorView,
	H1,
	H2,
	KV,
	Loading,
	Muted,
	Row,
	Screen,
	VerificationBadge
} from '@/components/Ui';
import { useQuery } from '@/hooks/useQuery';
import { formatDate, formatDateTime, titleCase } from '@/lib/format';
import { q } from '@/lib/queries';
import { space, useTheme } from '@/lib/theme';

const CONDITION_LABELS: Record<string, string> = {
	apparent_growth: 'Apparent growth',
	possible_bleaching: 'Possible bleaching',
	fragmentation: 'Fragmentation',
	partial_mortality: 'Partial mortality',
	possible_loss: 'Possible loss',
	restoration_activity: 'Restoration activity'
};

export default function ReefEntityHistory() {
	const { id } = useLocalSearchParams<{ id: string }>();
	const t = useTheme();
	const history = useQuery(id ? `reef:${id}:history` : null, (api) => q.entityHistory(api, id!), {
		maxAgeMs: 300_000
	});
	const h = history.data;

	return (
		<>
			<Stack.Screen options={{ title: h?.entity.code ?? 'Reef entity' }} />
			<Screen refreshing={history.refreshing} onRefresh={history.refetch}>
				{history.loading && !h ? (
					<Loading />
				) : history.error && !h ? (
					<ErrorView message={history.error} onRetry={history.refetch} />
				) : h ? (
					<>
						<H1>{h.entity.code}</H1>
						<Text style={{ color: t.text, fontSize: 16 }}>
							{h.entity.name ?? titleCase(h.entity.kind)}
						</Text>
						<Row style={{ marginVertical: space.sm }}>
							<Badge tone="accent">{titleCase(h.entity.kind)}</Badge>
							<Badge>{h.entity.status.toLowerCase()}</Badge>
							{h.entity.depth_m != null ? (
								<Badge>{h.entity.depth_m.toFixed(1)} m</Badge>
							) : null}
						</Row>
						{h.entity.description ? (
							<Text style={{ color: t.text, lineHeight: 20 }}>
								{h.entity.description}
							</Text>
						) : null}

						<Card style={{ marginTop: space.md }}>
							<H2>Observation coverage</H2>
							<KV label="Observations" value={String(h.coverage.observation_count)} />
							<KV
								label="First observed"
								value={formatDate(h.coverage.first_observed_at)}
							/>
							<KV
								label="Last observed"
								value={formatDate(h.coverage.last_observed_at)}
							/>
							<Muted small>{h.coverage.note}</Muted>
						</Card>

						<H2>Timeline</H2>
						<Muted small>
							Chronological observations. Condition flags are observer notes, not
							measurements; an entity missing from one video is not assumed lost.
						</Muted>
						<View style={{ height: space.sm }} />
						{h.observations.length === 0 ? (
							<Muted>No observations recorded yet.</Muted>
						) : (
							h.observations.map((entry, i) => {
								const o = entry.observation;
								const flags = Object.entries(o.condition ?? {}).filter(
									([, v]) => (v as { flag?: boolean })?.flag
								);
								return (
									<Card key={o.id}>
										<Row>
											<Text style={{ color: t.text, fontWeight: '700' }}>
												{formatDate(o.observed_at)}
											</Text>
											{i === 0 ? <Badge tone="teal">latest</Badge> : null}
											<VerificationBadge state={o.verification_state} />
										</Row>
										{entry.identification ? (
											<Muted small>
												Taxonomy:{' '}
												<Text style={{ fontStyle: 'italic' }}>
													{entry.identification.display_name}
												</Text>{' '}
												({entry.identification.source})
											</Muted>
										) : null}
										{entry.match ? (
											<Muted small>
												Match {entry.match.status.toLowerCase()} · overall{' '}
												{Math.round(entry.match.overall_score)}/100 ·{' '}
												{titleCase(entry.match.method)}
												{entry.match.components
													? ` · visual ${pct(entry.match.components.visual)} · shape ${pct(entry.match.components.shape)} · taxonomy ${pct(entry.match.components.taxonomy)} · plot ${pct(entry.match.components.plot)}`
													: ''}
											</Muted>
										) : null}
										{o.depth_m != null ? (
											<Muted small>
												Depth {o.depth_m.toFixed(1)} m
												{o.depth_source
													? ` (${titleCase(o.depth_source)})`
													: ''}
											</Muted>
										) : null}
										{flags.length ? (
											<Row style={{ marginTop: space.xs }}>
												{flags.map(([k, v]) => (
													<Badge key={k} tone="warning">
														{CONDITION_LABELS[k] ?? titleCase(k)}
														{(v as { note?: string }).note
															? `: ${(v as { note?: string }).note}`
															: ''}
													</Badge>
												))}
											</Row>
										) : null}
										{o.coverage_note ? (
											<Muted small>Coverage: {o.coverage_note}</Muted>
										) : null}
										{o.notes ? (
											<Text style={{ color: t.text, marginTop: 4 }}>
												{o.notes}
											</Text>
										) : null}
										{entry.reviews.length ? (
											<>
												<Divider />
												{entry.reviews.map((r) => (
													<Muted key={r.id} small>
														{formatDateTime(r.created_at)} ·{' '}
														{r.reviewer_role ?? 'reviewer'}:{' '}
														{r.from_state} → {r.to_state}
														{r.rationale ? ` — ${r.rationale}` : ''}
													</Muted>
												))}
											</>
										) : null}
									</Card>
								);
							})
						)}

						{h.taxonomy_history.length ? (
							<Card>
								<H2>Taxonomy history</H2>
								{h.taxonomy_history.map((ti) => (
									<Row key={ti.id} style={{ paddingVertical: 4 }}>
										<Text style={{ color: t.text, fontStyle: 'italic' }}>
											{ti.display_name}
										</Text>
										<Badge>{ti.source}</Badge>
										<VerificationBadge state={ti.verification_state} />
										<Muted small>{formatDate(ti.created_at)}</Muted>
									</Row>
								))}
							</Card>
						) : null}

						{h.entity_reviews.length ? (
							<Card>
								<H2>Reviewer comments</H2>
								{h.entity_reviews.map((r) => (
									<Muted key={r.id} small>
										{formatDateTime(r.created_at)} ·{' '}
										{r.reviewer_role ?? 'reviewer'} → {r.to_state}
										{r.rationale ? `: ${r.rationale}` : ''}
									</Muted>
								))}
							</Card>
						) : null}
					</>
				) : null}
			</Screen>
		</>
	);
}

function pct(v?: number): string {
	return v == null ? 'n/a' : `${Math.round(v * 100)}%`;
}
