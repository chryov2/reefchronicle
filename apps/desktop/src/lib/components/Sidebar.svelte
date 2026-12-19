<script lang="ts">
	import { page } from '$app/state';
	import { library } from '$lib/state/library.svelte';
	import { jobs } from '$lib/state/jobs.svelte';
	import Icon from './Icon.svelte';

	const nav = [
		{ href: '/dives', label: 'Dives', icon: 'dive' as const },
		{ href: '/media', label: 'All media', icon: 'film' as const },
		{ href: '/passport', label: 'Passport', icon: 'passport' as const },
		{ href: '/projects', label: 'Projects', icon: 'project' as const },
		{ href: '/sites', label: 'Reef sites', icon: 'site' as const },
		{ href: '/reef', label: 'Reef entities', icon: 'gps' as const },
		{ href: '/review', label: 'Review', icon: 'check' as const },
		{ href: '/research', label: 'Research', icon: 'search' as const },
		{ href: '/sync', label: 'Sync & sharing', icon: 'link' as const },
		{ href: '/jobs', label: 'Processing', icon: 'jobs' as const },
		{ href: '/settings', label: 'Settings', icon: 'settings' as const }
	];

	function active(href: string) {
		return page.url.pathname === href || page.url.pathname.startsWith(href + '/');
	}

	const recent = $derived(library.dives.slice(0, 12));

	function diveTitle(d: (typeof library.dives)[number]) {
		const n = d.dive_number != null ? `#${d.dive_number}` : 'Dive';
		return d.site_name ? `${n} · ${d.site_name}` : n;
	}
</script>

<nav class="sidebar" aria-label="Main">
	<ul class="primary">
		{#each nav as item (item.href)}
			<li>
				<a href={item.href} class:active={active(item.href)}>
					<Icon name={item.icon} />
					<span class="grow truncate">{item.label}</span>
					{#if item.href === '/jobs' && jobs.active.length > 0}
						<span class="badge badge-accent">{jobs.active.length}</span>
					{/if}
				</a>
			</li>
		{/each}
	</ul>

	<div class="section">
		<h4>Recent dives</h4>
		{#if !library.divesLoaded}
			<p class="faint small">Loading…</p>
		{:else if recent.length === 0}
			<p class="faint small">No dives yet. Create one to start importing footage.</p>
		{:else}
			<ul class="dives">
				{#each recent as d (d.id)}
					<li>
						<a
							href="/dives/{d.id}"
							class:active={page.url.pathname === `/dives/${d.id}`}
						>
							<span class="truncate grow">{diveTitle(d)}</span>
							{#if d.media_count > 0}<span class="count">{d.media_count}</span>{/if}
						</a>
					</li>
				{/each}
			</ul>
		{/if}
	</div>

	<div class="section foot">
		<p class="faint small">
			Original footage never leaves this computer unless you choose to share it.
		</p>
	</div>
</nav>

<style>
	.sidebar {
		display: flex;
		flex-direction: column;
		height: 100%;
		background: var(--bg-panel);
		border-right: 1px solid var(--border);
		overflow: hidden;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.primary {
		padding: var(--space-2);
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	a {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0.45rem 0.6rem;
		border-radius: var(--radius-md);
		color: var(--text);
		font-size: var(--text-sm);
		font-weight: 500;
		text-decoration: none;
	}
	a:hover {
		background: var(--bg-hover);
		text-decoration: none;
	}
	a.active {
		background: var(--accent-soft);
		color: var(--accent);
	}
	.section {
		padding: var(--space-3) var(--space-3) var(--space-2);
		border-top: 1px solid var(--border);
		min-height: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.section:not(.foot) {
		flex: 1;
	}
	.dives {
		overflow: auto;
		min-height: 0;
		display: flex;
		flex-direction: column;
		gap: 1px;
	}
	.dives a {
		padding: 0.3rem 0.5rem;
		font-weight: 400;
		color: var(--text-muted);
	}
	.dives a.active {
		color: var(--accent);
	}
	.count {
		font-size: var(--text-xs);
		color: var(--text-faint);
		font-family: var(--font-mono);
	}
	.small {
		font-size: var(--text-xs);
		line-height: 1.4;
	}
	.foot {
		margin-top: auto;
	}
</style>
