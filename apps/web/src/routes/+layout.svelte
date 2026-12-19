<script lang="ts">
	import '../app.css';
	import favicon from '$lib/assets/favicon.svg';
	import { page } from '$app/state';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();

	const nav = [
		{ href: '/dives', label: 'Dives' },
		{ href: '/species', label: 'Species' },
		{ href: '/sites', label: 'Sites' },
		{ href: '/reef', label: 'Reef' },
		{ href: '/projects', label: 'Projects' }
	];
	const active = (href: string) =>
		page.url.pathname === href || page.url.pathname.startsWith(href + '/');
	const isReviewer = $derived(
		data.user?.memberships.some((m) =>
			['REVIEWER', 'RESEARCHER', 'ORG_ADMIN'].includes(m.role)
		) ?? false
	);
	const nextTheme = $derived(data.theme === 'reef-dark' ? 'reef-light' : 'reef-dark');
	const returnTo = $derived(page.url.pathname + page.url.search);
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<title>ReefChronicle</title>
</svelte:head>

<div class="flex min-h-screen flex-col">
	<header class="sticky top-0 z-30 border-b border-base-300 bg-base-100/90 backdrop-blur">
		<div class="mx-auto flex max-w-6xl items-center gap-3 px-4 py-2">
			<a href="/" class="flex items-center gap-2 font-bold tracking-tight">
				<span
					class="inline-block h-5 w-5 rounded-md bg-gradient-to-br from-primary via-secondary to-accent"
					aria-hidden="true"
				></span>
				ReefChronicle
			</a>
			<nav class="ml-4 hidden gap-1 md:flex" aria-label="Main">
				{#each nav as item (item.href)}
					<a
						href={item.href}
						class="btn btn-ghost btn-sm {active(item.href)
							? 'bg-primary/10 text-primary'
							: ''}"
						aria-current={active(item.href) ? 'page' : undefined}>{item.label}</a
					>
				{/each}
				{#if isReviewer}
					<a
						href="/review"
						class="btn btn-ghost btn-sm {active('/review')
							? 'bg-primary/10 text-primary'
							: ''}">Review</a
					>
				{/if}
			</nav>
			<div class="ml-auto flex items-center gap-2">
				<form method="POST" action="/theme">
					<input type="hidden" name="theme" value={nextTheme} />
					<input type="hidden" name="return_to" value={returnTo} />
					<button
						class="btn btn-ghost btn-sm btn-square"
						title="Switch theme"
						aria-label="Switch theme"
					>
						{#if data.theme === 'reef-dark'}☀︎{:else}☾{/if}
					</button>
				</form>
				{#if data.user}
					<div class="dropdown dropdown-end">
						<button class="btn btn-ghost btn-sm" aria-haspopup="menu">
							<span class="max-w-32 truncate">{data.user.display_name}</span> ▾
						</button>
						<ul
							class="dropdown-content menu z-40 mt-2 w-56 rounded-box border border-base-300 bg-base-100 p-2 shadow"
							role="menu"
						>
							<li><a href="/me">Profile</a></li>
							<li><a href="/me/passport">Species passport</a></li>
							<li><a href="/me/impact">My impact</a></li>
							{#each data.user.memberships as m (m.org_id)}
								<li><a href="/orgs/{m.org_slug}">{m.org_name}</a></li>
							{/each}
							<li>
								<form method="POST" action="/auth/logout">
									<button type="submit">Sign out</button>
								</form>
							</li>
						</ul>
					</div>
				{:else}
					<a
						class="btn btn-primary btn-sm"
						href="/login?return_to={encodeURIComponent(returnTo)}"
						data-sveltekit-reload>Sign in</a
					>
				{/if}
			</div>
		</div>
		<nav class="flex gap-1 overflow-x-auto px-3 pb-2 md:hidden" aria-label="Main (mobile)">
			{#each nav as item (item.href)}
				<a
					href={item.href}
					class="btn btn-ghost btn-xs {active(item.href) ? 'text-primary' : ''}"
					>{item.label}</a
				>
			{/each}
			{#if isReviewer}<a href="/review" class="btn btn-ghost btn-xs">Review</a>{/if}
		</nav>
	</header>

	<main class="mx-auto w-full max-w-6xl flex-1 px-4 py-6">
		{@render children()}
	</main>

	<footer class="border-t border-base-300 bg-base-100">
		<div
			class="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2 px-4 py-4 text-xs opacity-70"
		>
			<span>ReefChronicle · local-first marine video analysis and reef monitoring</span>
			<span
				>Original footage stays on the diver's computer. Taxonomy facts cite WoRMS and OBIS.</span
			>
		</div>
	</footer>
</div>
