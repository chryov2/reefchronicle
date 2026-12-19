import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { useCallback, useMemo, useState } from 'react';
import { StyleSheet, Text, TextInput, View } from 'react-native';
import { Button, ErrorView, H1, Loading, Muted, Screen } from '@/components/Ui';
import { useInvalidate, useQuery } from '@/hooks/useQuery';
import { useMutation } from '@/hooks/useMutation';
import { ApiError, unwrap, type Dive } from '@/lib/api';
import { divePatchBody, q, type DiveEdit } from '@/lib/queries';
import { radius, space, useTheme } from '@/lib/theme';

function numOrNull(v: string): number | null {
	const t = v.trim();
	if (!t) return null;
	const n = Number(t);
	return Number.isFinite(n) ? n : null;
}

export default function EditDive() {
	const { id } = useLocalSearchParams<{ id: string }>();
	const router = useRouter();
	const t = useTheme();
	const invalidate = useInvalidate();
	const dive = useQuery(id ? `dive:${id}` : null, (api) => q.dive(api, id!));
	const [overrides, setOverrides] = useState<Record<string, string>>({});
	const [conflict, setConflict] = useState<Dive | null>(null);
	const [notice, setNotice] = useState<string | null>(null);

	// Form values derive from the loaded dive plus the user's edits (no effect needed).
	const form = useMemo<Record<string, string>>(() => {
		const d = dive.data;
		const base: Record<string, string> = d
			? {
					site_name: d.site_name ?? '',
					max_depth_m: d.max_depth_m?.toString() ?? '',
					duration_min: d.duration_s != null ? (d.duration_s / 60).toFixed(0) : '',
					water_temp_c: d.water_temp_c?.toString() ?? '',
					visibility_m: d.visibility_m?.toString() ?? '',
					buddies: (d.buddies ?? []).join(', '),
					notes: d.notes ?? ''
				}
			: {};
		return { ...base, ...overrides };
	}, [dive.data, overrides]);
	const setForm = (updater: (f: Record<string, string>) => Record<string, string>) =>
		setOverrides((o) => updater({ ...form, ...o }));

	const buildEdit = useCallback((): DiveEdit => {
		const mins = numOrNull(form.duration_min ?? '');
		return {
			site_name: form.site_name?.trim() || undefined,
			max_depth_m: numOrNull(form.max_depth_m ?? ''),
			duration_s: mins == null ? null : mins * 60,
			water_temp_c: numOrNull(form.water_temp_c ?? ''),
			visibility_m: numOrNull(form.visibility_m ?? ''),
			buddies: (form.buddies ?? '')
				.split(',')
				.map((s) => s.trim())
				.filter(Boolean),
			notes: form.notes?.trim() || undefined
		};
	}, [form]);

	const save = useMutation<{ base: Dive; edit: DiveEdit }, Dive>(
		(api, { base, edit }) =>
			unwrap(
				api.PATCH('/dives/{id}', {
					params: { path: { id: base.id } },
					body: divePatchBody(base, edit) as never
				})
			) as Promise<Dive>,
		({ base, edit }) => ({
			method: 'PATCH',
			path: `/dives/${base.id}`,
			body: divePatchBody(base, edit)
		})
	);

	const onSave = async (base: Dive) => {
		setConflict(null);
		try {
			const r = await save.mutate({ base, edit: buildEdit() });
			await invalidate('dive');
			if (r.queued) setNotice('Saved offline. It will sync when you are back online.');
			else router.back();
		} catch (e) {
			if (e instanceof ApiError && e.isConflict && e.current) setConflict(e.current as Dive);
		}
	};

	const field = (
		key: string,
		label: string,
		props: Partial<React.ComponentProps<typeof TextInput>> = {}
	) => (
		<View style={{ marginBottom: space.md }}>
			<Text
				style={{
					color: t.muted,
					fontSize: 12,
					fontWeight: '600',
					textTransform: 'uppercase',
					marginBottom: 4
				}}
			>
				{label}
			</Text>
			<TextInput
				style={[
					styles.input,
					{ backgroundColor: t.panel, borderColor: t.border, color: t.text },
					props.multiline && { minHeight: 90 }
				]}
				value={form[key] ?? ''}
				onChangeText={(v) => setForm((f) => ({ ...f, [key]: v }))}
				placeholderTextColor={t.faint}
				accessibilityLabel={label}
				{...props}
			/>
		</View>
	);

	const d = dive.data;
	return (
		<>
			<Stack.Screen options={{ title: 'Edit dive' }} />
			<Screen>
				{dive.loading && !d ? (
					<Loading />
				) : dive.error && !d ? (
					<ErrorView message={dive.error} onRetry={dive.refetch} />
				) : d ? (
					<>
						<H1>Dive #{d.dive_number ?? '—'}</H1>
						<Muted>
							Basic metadata only. Telemetry-derived values keep their provenance when
							you edit them here (they become manual).
						</Muted>
						<View style={{ height: space.lg }} />
						{field('site_name', 'Dive site', { placeholder: 'Site name' })}
						{field('max_depth_m', 'Max depth (m)', { keyboardType: 'decimal-pad' })}
						{field('duration_min', 'Duration (min)', { keyboardType: 'number-pad' })}
						{field('water_temp_c', 'Water temperature (°C)', {
							keyboardType: 'decimal-pad'
						})}
						{field('visibility_m', 'Visibility (m)', { keyboardType: 'number-pad' })}
						{field('buddies', 'Buddies (comma separated)')}
						{field('notes', 'Notes', { multiline: true })}
						{save.error ? <ErrorView message={save.error} /> : null}
						{conflict ? (
							<View style={[styles.conflict, { borderColor: t.warning }]}>
								<Text style={{ color: t.text, fontWeight: '600' }}>
									This dive changed elsewhere (version {conflict.version}).
								</Text>
								<Muted small>
									Review the current values, then save again to apply your edits
									on top of them.
								</Muted>
								<View style={{ height: space.sm }} />
								<Button
									title="Load current values"
									kind="secondary"
									onPress={() => {
										void dive.refetch();
										setConflict(null);
									}}
								/>
							</View>
						) : null}
						{notice ? <Muted>{notice}</Muted> : null}
						<View style={{ flexDirection: 'row', gap: space.sm, marginTop: space.md }}>
							<Button title="Cancel" kind="secondary" onPress={() => router.back()} />
							<Button
								title="Save"
								onPress={() => void onSave(conflict ?? d)}
								busy={save.busy}
							/>
						</View>
					</>
				) : null}
			</Screen>
		</>
	);
}

const styles = StyleSheet.create({
	input: { borderWidth: 1, borderRadius: radius.md, padding: 10, minHeight: 44, fontSize: 15 },
	conflict: { borderWidth: 1, borderRadius: radius.md, padding: space.md, marginBottom: space.md }
});
