<script lang="ts">
	import type { Dive, DivePatch, FieldProvenance } from '@reefchronicle/shared-types';
	import {
		CURRENT_LEVELS,
		VISIBILITY_LABELS,
		VISIBILITY_LEVELS
	} from '@reefchronicle/shared-types';
	import { diveProvenance } from '$lib/api/library';
	import { library } from '$lib/state/library.svelte';
	import { ui } from '$lib/state/ui.svelte';

	let { dive }: { dive: Dive } = $props();

	let provenance = $state<Record<string, FieldProvenance>>({});
	let saving = $state<string | null>(null);

	$effect(() => {
		const id = dive.id;
		diveProvenance(id)
			.then((rows) => {
				provenance = Object.fromEntries(rows.map((r) => [r.field, r]));
			})
			.catch(() => {});
	});

	const SOURCE_LABELS: Record<string, string> = {
		MANUAL: 'entered manually',
		VIDEO_METADATA: 'from video metadata',
		GPMF: 'from GoPro telemetry',
		DIVE_COMPUTER_FIT: 'from dive computer (FIT)',
		DIVE_COMPUTER_UDDF: 'from dive computer (UDDF)',
		CSV: 'from CSV import',
		AI: 'proposed by AI'
	};

	function sourceOf(field: string): string | null {
		const p = provenance[field];
		return p ? (SOURCE_LABELS[p.source] ?? p.source) : null;
	}

	async function save(field: keyof DivePatch, value: unknown) {
		saving = field;
		try {
			const updated = await library.updateDive(dive.id, { [field]: value } as DivePatch);
			const rows = await diveProvenance(updated.id);
			provenance = Object.fromEntries(rows.map((r) => [r.field, r]));
		} catch (e) {
			ui.error(e, 'Could not save');
		} finally {
			saving = null;
		}
	}

	function numberOrNull(v: string): number | null {
		const t = v.trim();
		if (t === '') return null;
		const n = Number(t);
		return Number.isFinite(n) ? n : null;
	}
	function textOrNull(v: string): string | null {
		const t = v.trim();
		return t === '' ? null : t;
	}
	function listFromText(v: string): string[] {
		return v
			.split(',')
			.map((s) => s.trim())
			.filter(Boolean);
	}

	/** Local datetime input value from an ISO instant (keeps the user's wall clock). */
	function toLocalInput(iso: string | null): string {
		if (!iso) return '';
		const d = new Date(iso);
		if (Number.isNaN(d.getTime())) return '';
		const pad = (n: number) => String(n).padStart(2, '0');
		return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
	}
	function fromLocalInput(v: string): string | null {
		if (!v) return null;
		const d = new Date(v);
		return Number.isNaN(d.getTime()) ? null : d.toISOString();
	}
</script>

{#snippet prov(field: string)}
	{#if sourceOf(field)}
		<span class="prov" title="Provenance">{sourceOf(field)}</span>
	{/if}
{/snippet}

<div class="form">
	<div class="grid">
		<div class="field">
			<label for="f-number">Dive number {@render prov('dive_number')}</label>
			<input
				id="f-number"
				class="input"
				type="number"
				value={dive.dive_number ?? ''}
				onchange={(e) => save('dive_number', numberOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field span2">
			<label for="f-site">Dive site {@render prov('site_name')}</label>
			<input
				id="f-site"
				class="input"
				type="text"
				placeholder="e.g. Crystal Bay, Nusa Penida"
				value={dive.site_name ?? ''}
				onchange={(e) => save('site_name', textOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field span2">
			<label for="f-start">Date and time {@render prov('started_at')}</label>
			<input
				id="f-start"
				class="input"
				type="datetime-local"
				value={toLocalInput(dive.started_at)}
				onchange={(e) => save('started_at', fromLocalInput(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-tz">Time zone {@render prov('timezone')}</label>
			<input
				id="f-tz"
				class="input"
				type="text"
				placeholder={Intl.DateTimeFormat().resolvedOptions().timeZone}
				value={dive.timezone ?? ''}
				onchange={(e) => save('timezone', textOrNull(e.currentTarget.value))}
			/>
		</div>

		<div class="field">
			<label for="f-lat">Surface latitude {@render prov('surface_latitude')}</label>
			<input
				id="f-lat"
				class="input"
				type="number"
				step="0.000001"
				min="-90"
				max="90"
				value={dive.surface_latitude ?? ''}
				onchange={(e) => save('surface_latitude', numberOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-lon">Surface longitude {@render prov('surface_longitude')}</label>
			<input
				id="f-lon"
				class="input"
				type="number"
				step="0.000001"
				min="-180"
				max="180"
				value={dive.surface_longitude ?? ''}
				onchange={(e) => save('surface_longitude', numberOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-duration">Duration (min) {@render prov('duration_s')}</label>
			<input
				id="f-duration"
				class="input"
				type="number"
				step="0.1"
				min="0"
				value={dive.duration_s != null ? +(dive.duration_s / 60).toFixed(1) : ''}
				onchange={(e) => {
					const m = numberOrNull(e.currentTarget.value);
					save('duration_s', m == null ? null : m * 60);
				}}
			/>
		</div>

		<div class="field">
			<label for="f-max">Max depth (m) {@render prov('max_depth_m')}</label>
			<input
				id="f-max"
				class="input"
				type="number"
				step="0.1"
				min="0"
				value={dive.max_depth_m ?? ''}
				onchange={(e) => save('max_depth_m', numberOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-avg">Avg depth (m) {@render prov('avg_depth_m')}</label>
			<input
				id="f-avg"
				class="input"
				type="number"
				step="0.1"
				min="0"
				value={dive.avg_depth_m ?? ''}
				onchange={(e) => save('avg_depth_m', numberOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-temp">Water temp (°C) {@render prov('water_temp_c')}</label>
			<input
				id="f-temp"
				class="input"
				type="number"
				step="0.1"
				value={dive.water_temp_c ?? ''}
				onchange={(e) => save('water_temp_c', numberOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-vis">Visibility (m) {@render prov('visibility_m')}</label>
			<input
				id="f-vis"
				class="input"
				type="number"
				step="1"
				min="0"
				value={dive.visibility_m ?? ''}
				onchange={(e) => save('visibility_m', numberOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-current">Current {@render prov('current')}</label>
			<select
				id="f-current"
				class="select"
				value={dive.current ?? ''}
				onchange={(e) => save('current', textOrNull(e.currentTarget.value))}
			>
				<option value="">Not recorded</option>
				{#each CURRENT_LEVELS as c (c)}<option value={c}
						>{c.charAt(0) + c.slice(1).toLowerCase()}</option
					>{/each}
			</select>
		</div>
		<div class="field">
			<label for="f-visibility">Sharing</label>
			<select
				id="f-visibility"
				class="select"
				value={dive.visibility}
				onchange={(e) => save('visibility', e.currentTarget.value)}
			>
				{#each VISIBILITY_LEVELS as v (v)}<option value={v}>{VISIBILITY_LABELS[v]}</option
					>{/each}
			</select>
		</div>

		<div class="field span2">
			<label for="f-buddies">Buddies (comma separated) {@render prov('buddies')}</label>
			<input
				id="f-buddies"
				class="input"
				type="text"
				value={dive.buddies.join(', ')}
				onchange={(e) => save('buddies', listFromText(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-dm">Divemaster {@render prov('divemaster')}</label>
			<input
				id="f-dm"
				class="input"
				type="text"
				value={dive.divemaster ?? ''}
				onchange={(e) => save('divemaster', textOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field">
			<label for="f-op">Operator {@render prov('operator_name')}</label>
			<input
				id="f-op"
				class="input"
				type="text"
				value={dive.operator_name ?? ''}
				onchange={(e) => save('operator_name', textOrNull(e.currentTarget.value))}
			/>
		</div>
		<div class="field span2">
			<label for="f-equipment">Equipment (comma separated) {@render prov('equipment')}</label>
			<input
				id="f-equipment"
				class="input"
				type="text"
				placeholder="GoPro HERO12, 5 mm wetsuit, 12 L steel"
				value={dive.equipment.join(', ')}
				onchange={(e) => save('equipment', listFromText(e.currentTarget.value))}
			/>
		</div>
		<div class="field span4">
			<label for="f-notes">Notes {@render prov('notes')}</label>
			<textarea
				id="f-notes"
				class="textarea"
				value={dive.notes ?? ''}
				onchange={(e) => save('notes', textOrNull(e.currentTarget.value))}></textarea>
		</div>
	</div>
	<p class="faint tiny">
		{#if saving}Saving {saving}…{:else}Changes save when you leave a field. Version {dive.version}.{/if}
	</p>
</div>

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: var(--space-3);
	}
	.span2 {
		grid-column: span 2;
	}
	.span4 {
		grid-column: span 4;
	}
	.prov {
		font-weight: 400;
		text-transform: none;
		letter-spacing: 0;
		color: var(--teal);
		font-size: var(--text-2xs);
	}
	.tiny {
		font-size: var(--text-xs);
		margin-top: var(--space-2);
	}
	@media (max-width: 1100px) {
		.grid {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.span4 {
			grid-column: span 2;
		}
	}
</style>
