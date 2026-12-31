<script lang="ts">
	import '$lib/styles/app.css';
	import favicon from '$lib/assets/favicon.svg';
	import { onMount } from 'svelte';
	import Sidebar from '$lib/components/Sidebar.svelte';
	import Toasts from '$lib/components/Toasts.svelte';
	import { library } from '$lib/state/library.svelte';
	import { jobs } from '$lib/state/jobs.svelte';
	import { sightings } from '$lib/state/sightings.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import { onEvent } from '$lib/api/client';
	import type { FfmpegStatus } from '@reefchronicle/shared-types';

	let { children } = $props();

	onMount(() => {
		ui.init();
		library.start();
		jobs.start();
		sightings.start();
		const off = onEvent<FfmpegStatus>('ffmpeg:status', (s) => {
			if (!s.available) {
				ui.toast(
					'warning',
					'FFmpeg not found',
					s.error ?? 'Video import needs FFmpeg. See Settings for instructions.',
					0
				);
			}
		});
		return () => {
			off();
			library.stop();
			jobs.stop();
			sightings.stop();
		};
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
</svelte:head>

<div class="shell">
	<aside class="sidebar-slot"><Sidebar /></aside>
	<div class="content">
		{@render children()}
	</div>
	<footer class="statusbar">
		<span class="faint">Local-first · processing on this computer</span>
		<span class="grow"></span>
		{#if jobs.active.length > 0}
			<a href="/jobs" class="faint"
				>{jobs.active.length} job{jobs.active.length === 1 ? '' : 's'} active</a
			>
		{:else}
			<span class="faint">Idle</span>
		{/if}
	</footer>
</div>
<Toasts />

<style>
	.shell {
		display: grid;
		grid-template-columns: var(--sidebar-width) 1fr;
		grid-template-rows: 1fr var(--statusbar-height);
		height: 100vh;
		overflow: hidden;
	}
	.sidebar-slot {
		grid-row: 1;
		min-height: 0;
	}
	.content {
		grid-row: 1;
		min-width: 0;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}
	.statusbar {
		grid-column: 1 / -1;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: 0 var(--space-4);
		font-size: var(--text-xs);
		background: var(--bg-panel);
		border-top: 1px solid var(--border);
	}
</style>
