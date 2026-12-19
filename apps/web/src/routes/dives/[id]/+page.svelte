<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import VerificationBadge from '$lib/components/VerificationBadge.svelte';
	import EmptyState from '$lib/components/EmptyState.svelte';
	import {
		LOCATION_PRECISION_LABELS,
		VISIBILITY_LABELS,
		formatBytes,
		formatDate,
		formatDateTime,
		formatDepth,
		formatDuration,
		formatTemp,
		formatTimecode,
		titleCase
	} from '$lib/format';
	let { data }: PageProps = $props();
	const d = $derived(data.dive);
	const prov = $derived((d.field_provenance ?? {}) as Record<string, { source: string }>);
	const src = (field: string) => prov[field]?.source;
	const depthSamples = $derived(
		data.telemetry
			.flatMap((t) => (t.samples ?? []).filter((s) => s.depth_m != null))
			.slice(0, 2000)
	);
	const maxDepth = $derived(Math.max(1, ...depthSamples.map((s) => s.depth_m ?? 0)));
	const maxT = $derived(Math.max(1, ...depthSamples.map((s) => s.t_s)));
	const profilePath = $derived(
		depthSamples.length > 1
			? depthSamples
					.map(
						(s, i) =>
							`${i === 0 ? 'M' : 'L'}${((s.t_s / maxT) * 100).toFixed(2)},${(((s.depth_m ?? 0) / maxDepth) * 100).toFixed(2)}`
					)
					.join(' ')
			: ''
	);
</script>

<svelte:head
	><title>Dive #{d.dive_number ?? ''} {d.site_name ?? ''} · ReefChronicle</title></svelte:head
>

<PageHeader
	title="Dive #{d.dive_number ?? '—'} · {d.site_name ?? 'Unnamed site'}"
	eyebrow={formatDateTime(d.started_at)}
	description={d.notes ?? undefined}
>
	{#snippet actions()}
		<span class="badge badge-outline">{VISIBILITY_LABELS[d.visibility] ?? d.visibility}</span>
		{#if data.owner}<span class="badge badge-ghost">by {data.owner.display_name}</span>{/if}
	{/snippet}
</PageHeader>

<div class="grid gap-6 lg:grid-cols-3">
	<section class="space-y-6 lg:col-span-2">
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Dive log</h2>
				<dl class="mt-2 grid grid-cols-2 gap-x-4 gap-y-2 text-sm sm:grid-cols-3">
					{#each [['Max depth', formatDepth(d.max_depth_m), 'max_depth_m'], ['Average depth', formatDepth(d.avg_depth_m), 'avg_depth_m'], ['Duration', formatDuration(d.duration_s), 'duration_s'], ['Water temperature', formatTemp(d.water_temp_c), 'water_temp_c'], ['Visibility', d.visibility_m != null ? `${d.visibility_m} m` : 'Unknown', 'visibility_m'], ['Current', d.current ? titleCase(d.current) : 'Unknown', 'current']] as [label, value, field] (label)}
						<div>
							<dt class="text-xs opacity-60">{label}</dt>
							<dd class="font-medium">
								{value}
								{#if src(field)}<span
										class="badge badge-ghost badge-xs"
										title="Source of this value">{titleCase(src(field))}</span
									>{/if}
							</dd>
						</div>
					{/each}
					<div>
						<dt class="text-xs opacity-60">Buddies</dt>
						<dd>{d.buddies?.length ? d.buddies.join(', ') : '—'}</dd>
					</div>
					<div>
						<dt class="text-xs opacity-60">Divemaster / operator</dt>
						<dd>
							{[d.divemaster, d.operator_name].filter(Boolean).join(' · ') || '—'}
						</dd>
					</div>
					<div>
						<dt class="text-xs opacity-60">Equipment</dt>
						<dd>{d.equipment?.length ? d.equipment.join(', ') : '—'}</dd>
					</div>
				</dl>
				{#if d.surface_latitude != null && d.surface_longitude != null}
					<p class="mt-3 text-xs opacity-70">
						Surface position {d.surface_latitude.toFixed(3)}, {d.surface_longitude.toFixed(
							3
						)} · {LOCATION_PRECISION_LABELS[
							d.location_precision ?? 'FULL'
						]}{d.location_source ? ` · from ${titleCase(d.location_source)}` : ''}
					</p>
				{:else}
					<p class="mt-3 text-xs opacity-70">
						Surface position: {d.location_precision === 'NONE'
							? 'withheld'
							: 'not recorded'}
					</p>
				{/if}
			</div>
		</div>

		<div>
			<h2 class="mb-3 text-lg font-semibold">
				Encounters <span class="badge badge-ghost">{data.encounters.length}</span>
			</h2>
			{#if data.encounters.length === 0}
				<EmptyState
					title="No shared encounters"
					description="Encounters appear once the diver analyses the footage locally and syncs the results."
				/>
			{:else}
				<ul class="grid gap-3 sm:grid-cols-2" data-testid="encounter-list">
					{#each data.encounters as e (e.id)}
						<li class="card border border-base-300 bg-base-100">
							<a href="/encounters/{e.id}" class="flex gap-3 p-3">
								<div
									class="h-16 w-24 shrink-0 overflow-hidden rounded-md bg-neutral"
								>
									{#if e.thumbnail_url}<img
											src={e.thumbnail_url}
											alt=""
											class="h-full w-full object-cover"
											loading="lazy"
										/>{/if}
								</div>
								<div class="min-w-0 flex-1">
									<div class="flex items-start justify-between gap-2">
										<h3 class="truncate font-medium">
											{e.identification?.display_name ??
												titleCase(e.category)}
										</h3>
										<VerificationBadge
											state={e.identification?.verification_state ??
												e.verification_state}
											size="xs"
										/>
									</div>
									<p class="text-xs opacity-60">
										{titleCase(e.category)} · {titleCase(e.kind)} · {formatTimecode(
											e.start_s
										)}–{formatTimecode(e.end_s)}
									</p>
									{#if e.identification?.display_rank && e.identification.display_rank !== 'species'}
										<p class="text-xs opacity-60">
											Identified to {e.identification.display_rank} level only
										</p>
									{/if}
								</div>
							</a>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</section>

	<aside class="space-y-6">
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Footage</h2>
				{#if data.media.length === 0}
					<p class="mt-2 text-sm opacity-70">No media metadata shared.</p>
				{:else}
					<ul class="mt-2 space-y-3">
						{#each data.media as m (m.id)}
							<li class="text-sm">
								{#if m.preview_url}
									<!-- svelte-ignore a11y_media_has_caption -->
									<video
										class="mb-1 w-full rounded-md bg-black"
										src={m.preview_url}
										controls
										preload="metadata"
										poster={m.thumbnail_url ?? undefined}
									></video>
								{:else if m.thumbnail_url}
									<img
										class="mb-1 w-full rounded-md"
										src={m.thumbnail_url}
										alt=""
									/>
								{/if}
								<div class="font-medium">{m.file_name}</div>
								<div class="text-xs opacity-60">
									{m.width}×{m.height} · {formatTimecode(m.duration_s)} · {formatBytes(
										m.file_size_bytes
									)}{m.camera_make
										? ` · ${m.camera_make} ${m.camera_model ?? ''}`
										: ''}
								</div>
								<div class="text-xs opacity-60">
									{m.preview_url
										? 'Shared preview clip'
										: m.thumbnail_url
											? 'Thumbnail shared'
											: "Original stays on the diver's computer"}
								</div>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Telemetry</h2>
				{#if data.telemetry.length === 0}
					<p class="mt-2 text-sm opacity-70">
						No dive-computer or camera telemetry shared.
					</p>
				{:else}
					{#if profilePath}
						<svg
							viewBox="0 0 100 100"
							preserveAspectRatio="none"
							class="mt-2 h-24 w-full rounded-md bg-base-200"
							role="img"
							aria-label="Depth profile"
						>
							<path
								d="{profilePath} L100,0 L0,0 Z"
								fill="var(--color-primary)"
								opacity="0.15"
							/>
							<path
								d={profilePath}
								fill="none"
								stroke="var(--color-primary)"
								stroke-width="1"
								vector-effect="non-scaling-stroke"
							/>
						</svg>
						<p class="text-xs opacity-60">
							Deepest {maxDepth.toFixed(1)} m over {formatTimecode(maxT)}
						</p>
					{/if}
					<ul class="mt-2 space-y-1 text-xs">
						{#each data.telemetry as t (t.id)}
							<li>
								{titleCase(t.source)}{t.device_make
									? ` · ${t.device_make} ${t.device_model ?? ''}`
									: ''} · {t.sample_count} samples{t.started_at
									? ` · ${formatDate(t.started_at)}`
									: ''}
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
		{#if data.site}
			<div class="card border border-base-300 bg-base-100">
				<div class="card-body p-4">
					<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">Site</h2>
					<a class="link link-primary" href="/sites?focus={data.site.id}"
						>{data.site.name}</a
					>
					<p class="text-xs opacity-60">
						{data.site.region ?? ''}
						{data.site.country_code ?? ''}
					</p>
				</div>
			</div>
		{/if}
	</aside>
</div>
