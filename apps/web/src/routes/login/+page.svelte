<script lang="ts">
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	let { data }: PageProps = $props();
	const personas = [
		['dev-diver', 'Dana Diver', 'Recreational diver who owns dives and encounters'],
		['dev-org-admin', 'Ola Organizer', 'Organization administrator of Reef Guardians'],
		['dev-researcher', 'Rae Researcher', 'Researcher with project access'],
		['dev-reviewer', 'Vic Verifier', 'Reviewer who verifies identifications and matches'],
		['dev-diver-2', 'Sam Secondo', 'A diver with no memberships (stranger)']
	];
	const login = (persona?: string) =>
		`/auth/login?return_to=${encodeURIComponent(data.returnTo)}${persona ? `&user=${persona}` : ''}`;
</script>

<svelte:head><title>Sign in · ReefChronicle</title></svelte:head>

<div class="mx-auto max-w-lg">
	<PageHeader
		title="Sign in"
		description="ReefChronicle uses your organization's or the platform's OpenID Connect identity provider. No passwords are stored here."
	/>
	<a class="btn btn-primary w-full" href={login()} data-testid="login-oidc"
		>Continue with {data.devIssuer ? 'the development issuer' : 'single sign-on'}</a
	>
	{#if data.devIssuer}
		<div class="mt-8">
			<h2 class="text-sm font-semibold tracking-wide uppercase opacity-70">
				Development personas
			</h2>
			<p class="mt-1 text-xs opacity-60">
				The embedded dev issuer ({data.issuer}) offers fixed personas. Pick one to sign in
				directly.
			</p>
			<ul class="mt-3 space-y-2">
				{#each personas as [subject, name, desc] (subject)}
					<li>
						<a
							class="flex items-center justify-between gap-3 rounded-box border border-base-300 bg-base-100 p-3 hover:border-primary"
							href={login(subject)}
							data-sveltekit-reload
							data-testid="persona-{subject}"
						>
							<span
								><span class="font-medium">{name}</span><span
									class="block text-xs opacity-60">{desc}</span
								></span
							>
							<span class="text-xs opacity-70">{subject}</span>
						</a>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
</div>
