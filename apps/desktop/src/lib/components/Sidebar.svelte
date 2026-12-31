<script lang="ts">
	import type { ComponentProps } from 'svelte';
	import { page } from '$app/state';
	import { library } from '$lib/state/library.svelte';
	import { jobs } from '$lib/state/jobs.svelte';
	import { sightings } from '$lib/state/sightings.svelte';
	import Icon from './Icon.svelte';

	type IconName = ComponentProps<typeof Icon>['name'];
	type NavItem = { href: string; label: string; icon: IconName };
	const nav: NavItem[] = [
		{ href: '/dives', label: 'Dives', icon: 'dive' },
		{ href: '/sightings', label: 'Sightings', icon: 'check' },
		{ href: '/passport', label: 'Passport', icon: 'passport' },
		{ href: '/reef', label: 'My corals', icon: 'gps' },
		{ href: '/sync', label: 'Sync & sharing', icon: 'link' },
		{ href: '/settings', label: 'Settings', icon: 'settings' }
	];
	const more: NavItem[] = [
		{ href: '/media', label: 'All media', icon: 'film' },
		{ href: '/projects', label: 'Projects', icon: 'project' },
		{ href: '/sites', label: 'Reef sites', icon: 'site' },
		{ href: '/review', label: 'Coral matches', icon: 'gps' },
		{ href: '/research', label: 'Research', icon: 'search' },
		{ href: '/jobs', label: 'Processing', icon: 'jobs' }
	];
	let moreOpen = $state(false);
	const showMore = $derived(moreOpen || more.some((m) => active(m.href)));

	function active(href: string) {
		const path = page.url.pathname;
		// A clip belongs to its dive, so opening one highlights Dives, not All media.
		if (path.startsWith('/media/')) return href === '/dives';
		return path === href || path.startsWith(href + '/');
	}

	const recent = $derived(library.dives.slice(0, 12));

	function diveTitle(d: (typeof library.dives)[number]) {
		const n = d.dive_number != null ? `#${d.dive_number}` : 'Dive';
		return d.site_name ? `${n} · ${d.site_name}` : n;
	}
</script>

<nav class="sidebar" aria-label="Main">
	{#snippet link(item: NavItem)}
		<li>
			<a
				href={item.href}
				title={item.label}
				class:active={active(item.href)}
				aria-current={active(item.href) ? 'page' : undefined}
			>
				<Icon name={item.icon} />
				<span class="label grow truncate">{item.label}</span>
				{#if item.href === '/jobs' && jobs.active.length > 0}
					<span class="badge badge-accent">{jobs.active.length}</span>
				{:else if item.href === '/sightings' && sightings.pending.length > 0}
					<span
						class="badge badge-accent"
						aria-label="{sightings.pending.length} sightings to check"
						>{sightings.pending.length}</span
					>
				{/if}
			</a>
		</li>
	{/snippet}
	<ul class="primary">
		{#each nav as item (item.href)}{@render link(item)}{/each}
		<li>
			<button
				class="more"
				title="More"
				aria-expanded={showMore}
				onclick={() => (moreOpen = !showMore)}
			>
				<Icon name={showMore ? 'chevron-down' : 'chevron-right'} />
				<span class="label grow">More</span>
			</button>
		</li>
		{#if showMore}{#each more as item (item.href)}{@render link(item)}{/each}{/if}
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
		flex: 0 1 auto;
		min-height: 0;
		overflow-y: auto;
	}
	a,
	.more {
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
	.more {
		width: 100%;
		border: 0;
		background: none;
		font-family: inherit;
		text-align: left;
		cursor: pointer;
	}
	a:hover,
	.more:hover {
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
		overflow: hidden;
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
		flex: none;
		margin-top: auto;
	}
	/* Same width as the token change in tokens.css: icons only. */
	@media (max-width: 1100px) {
		.section {
			display: none;
		}
		a,
		.more {
			position: relative;
			justify-content: center;
			padding: 0.6rem 0;
		}
		.label {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}
		.primary .badge {
			position: absolute;
			top: 0;
			right: 0;
			padding: 0 0.3rem;
			font-size: var(--text-2xs);
		}
	}
</style>
