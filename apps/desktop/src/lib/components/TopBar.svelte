<script lang="ts">
	import type { Snippet } from 'svelte';
	import { ui } from '$lib/state/ui.svelte';
	import { jobs } from '$lib/state/jobs.svelte';
	import Icon from './Icon.svelte';

	let {
		crumbs = [],
		actions
	}: { crumbs?: { label: string; href?: string }[]; actions?: Snippet } = $props();

	const themeIcon = $derived(
		ui.theme === 'light'
			? ('sun' as const)
			: ui.theme === 'dark'
				? ('moon' as const)
				: ('monitor' as const)
	);
	const running = $derived(jobs.running[0]);
</script>

<header class="topbar" data-tauri-drag-region>
	<div class="brand">
		<span class="logo" aria-hidden="true"></span>
		<span>ReefChronicle</span>
	</div>
	<nav class="crumbs" aria-label="Breadcrumb">
		{#each crumbs as c, i (i)}
			{#if i > 0}<span class="sep">/</span>{/if}
			{#if c.href}<a href={c.href}>{c.label}</a>{:else}<span class="current truncate"
					>{c.label}</span
				>{/if}
		{/each}
	</nav>
	<div class="spacer" data-tauri-drag-region></div>
	{#if running}
		<a href="/jobs" class="job-indicator" title={running.message ?? running.kind}>
			<span class="spinner"></span>
			<span class="truncate">{running.message ?? 'Processing'}</span>
			<span class="mono">{Math.round(running.progress * 100)}%</span>
		</a>
	{:else if jobs.active.length > 0}
		<a href="/jobs" class="job-indicator"
			><span class="spinner"></span>Queued {jobs.active.length}</a
		>
	{/if}
	{#if actions}{@render actions()}{/if}
	<button
		class="btn btn-ghost btn-icon"
		onclick={() => ui.cycleTheme()}
		title="Theme: {ui.theme}"
		aria-label="Switch theme (current: {ui.theme})"
	>
		<Icon name={themeIcon} />
	</button>
</header>

<style>
	.topbar {
		height: var(--topbar-height);
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: 0 var(--space-3) 0 var(--space-4);
		background: var(--bg-panel);
		border-bottom: 1px solid var(--border);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font-weight: 700;
		letter-spacing: -0.01em;
		white-space: nowrap;
		padding-right: var(--space-3);
		border-right: 1px solid var(--border);
	}
	.logo {
		flex: none;
		width: 1.125rem;
		height: 1.125rem;
		border-radius: 0.375rem;
		background: linear-gradient(
			135deg,
			var(--ocean-500),
			var(--teal-400) 60%,
			var(--seafoam-300)
		);
	}
	.crumbs {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-sm);
		min-width: 0;
	}
	.sep {
		color: var(--text-faint);
	}
	.current {
		font-weight: 600;
		max-width: 28rem;
	}
	.spacer {
		flex: 1;
		height: 100%;
	}
	.job-indicator {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-xs);
		color: var(--text-muted);
		padding: 0.25rem 0.6rem;
		border-radius: var(--radius-pill);
		background: var(--bg-sunken);
		max-width: 20rem;
		text-decoration: none;
	}
	.job-indicator:hover {
		color: var(--text);
	}
</style>
