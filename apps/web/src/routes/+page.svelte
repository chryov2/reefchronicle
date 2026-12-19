<script lang="ts">
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>ReefChronicle</title>
</svelte:head>

<main>
	<h1>ReefChronicle</h1>
	<p>
		Reef histories, shared dives and conservation projects, built from observations that divers
		process locally on their own computers.
	</p>

	<section aria-label="System status">
		<h2>Status</h2>
		{#if data.api.reachable}
			<p>API reachable (version {data.api.version}).</p>
		{:else}
			<p>API unreachable. Start it with <code>pnpm dev:api</code>.</p>
		{/if}
	</section>
</main>

<style>
	main {
		max-width: 42rem;
		margin: 3rem auto;
		padding: 0 1rem;
		font-family: system-ui, sans-serif;
		line-height: 1.5;
	}
</style>
