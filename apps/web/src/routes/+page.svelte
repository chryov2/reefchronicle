<script lang="ts">
	import type { PageProps } from './$types';
	import VerificationBadge from '$lib/components/VerificationBadge.svelte';
	import { formatTimecode, titleCase } from '$lib/format';

	let { data }: PageProps = $props();

	const steps = [
		['Import', 'Drop GoPro or phone footage into the desktop app. Files stay where they are.'],
		[
			'Analyze locally',
			'Open-vocabulary detection, SAM 2 segmentation and tracking run on your own computer.'
		],
		[
			'Review',
			'Every identification is a claim with confidence and a verification state. You confirm or correct it.'
		],
		[
			'Contribute',
			'Share only what you choose: thumbnails, clips and observations for reef monitoring projects.'
		]
	];
</script>

<svelte:head>
	<title>ReefChronicle · Your dives, the reef's memory</title>
	<meta
		name="description"
		content="Local-first marine video analysis for divers and reef monitoring programs."
	/>
</svelte:head>

<section
	class="relative overflow-hidden rounded-box bg-gradient-to-br from-[#06121f] via-[#0f2439] to-[#125a94] px-6 py-14 text-[#e6eef6] sm:px-12"
>
	<div class="relative z-10 max-w-2xl">
		<p class="text-xs font-semibold tracking-widest text-[#8fe3cf] uppercase">
			Local-first · citizen science · coral conservation
		</p>
		<h1 class="mt-3 text-4xl font-bold tracking-tight sm:text-5xl">
			Your dives, the reef's memory.
		</h1>
		<p class="mt-4 text-lg text-[#b9cfe3]">
			ReefChronicle turns underwater video into a personal logbook, a species passport and,
			when you choose, long-term observations of individual coral colonies. Heavy AI runs on
			your desktop. Original footage never leaves it unless you say so.
		</p>
		<div class="mt-6 flex flex-wrap gap-3">
			<a href="/dives" class="btn btn-accent">Explore shared dives</a>
			<a
				href="/reef"
				class="btn btn-outline border-[#8fe3cf] text-[#8fe3cf] hover:bg-[#8fe3cf] hover:text-[#06121f]"
				>Reef histories</a
			>
			{#if !data.user}<a href="/login" class="btn btn-ghost text-[#e6eef6]">Sign in</a>{/if}
		</div>
	</div>
	<div
		class="pointer-events-none absolute -right-20 -bottom-24 h-80 w-80 rounded-full bg-[#3fb3ad]/20 blur-3xl"
		aria-hidden="true"
	></div>
</section>

<section class="mt-10 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
	{#each steps as [title, body], i (title)}
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body">
				<div class="text-xs font-semibold text-secondary">Step {i + 1}</div>
				<h2 class="card-title text-base">{title}</h2>
				<p class="text-sm opacity-75">{body}</p>
			</div>
		</div>
	{/each}
</section>

<section class="mt-10 grid gap-6 lg:grid-cols-3">
	<div class="lg:col-span-2">
		<div class="mb-3 flex items-baseline justify-between">
			<h2 class="text-xl font-semibold">Recent shared sightings</h2>
			<a href="/dives" class="link link-primary text-sm">All dives</a>
		</div>
		{#if !data.apiReachable}
			<div class="alert alert-warning text-sm" role="alert">
				The ReefChronicle API is not reachable right now. Public content will appear once it
				is back.
			</div>
		{:else if data.encounters.length === 0}
			<div
				class="rounded-box border border-dashed border-base-300 p-8 text-center text-sm opacity-70"
			>
				No public sightings yet. Divers decide what to share; most footage stays private.
			</div>
		{:else}
			<ul class="grid gap-3 sm:grid-cols-2">
				{#each data.encounters as e (e.id)}
					<li class="card border border-base-300 bg-base-100">
						<div class="card-body p-4">
							<div class="flex items-center justify-between gap-2">
								<span class="font-medium">{titleCase(e.category)}</span>
								<VerificationBadge state={e.verification_state} size="xs" />
							</div>
							<p class="text-xs opacity-60">
								{titleCase(e.kind)} · {formatTimecode(e.start_s)}–{formatTimecode(
									e.end_s
								)}
							</p>
							<a class="link link-primary text-sm" href="/dives/{e.dive_id}"
								>Open dive</a
							>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</div>
	<aside class="space-y-6">
		<div>
			<h2 class="mb-3 text-xl font-semibold">Conservation projects</h2>
			{#if data.projects.length === 0}
				<p class="text-sm opacity-70">No public projects yet.</p>
			{:else}
				<ul class="space-y-2">
					{#each data.projects as p (p.id)}
						<li class="rounded-box border border-base-300 bg-base-100 p-3">
							<a class="font-medium link-hover" href="/projects/{p.id}">{p.name}</a>
							<p class="line-clamp-2 text-xs opacity-70">{p.description}</p>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
		<div class="rounded-box border border-secondary/30 bg-secondary/10 p-4 text-sm">
			<h3 class="font-semibold">Privacy promise</h3>
			<ul class="mt-2 list-inside list-disc space-y-1 opacity-80">
				<li>Full-resolution video is processed and stored on the diver's computer.</li>
				<li>Reef and restoration coordinates are never published automatically.</li>
				<li>AI output is labelled as unverified until a person reviews it.</li>
			</ul>
		</div>
	</aside>
</section>
