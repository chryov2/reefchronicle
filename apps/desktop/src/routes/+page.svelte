<script lang="ts">
	import type { WorkerHealth } from '@reefchronicle/shared-types';
	import { checkWorkerHealth } from '$lib/worker';

	let health = $state<WorkerHealth | null>(null);
	let error = $state<string | null>(null);
	let checking = $state(false);

	async function check() {
		checking = true;
		error = null;
		try {
			health = await checkWorkerHealth();
		} catch (e) {
			health = null;
			error = e instanceof Error ? e.message : String(e);
		} finally {
			checking = false;
		}
	}
</script>

<main>
	<h1>ReefChronicle Desktop</h1>
	<p>
		Video import and AI processing run on this computer. Original footage stays local unless you
		explicitly choose to share it.
	</p>

	<section aria-label="Local AI worker">
		<h2>Local AI worker</h2>
		<button type="button" onclick={check} disabled={checking}>
			{checking ? 'Checking…' : 'Check AI worker'}
		</button>
		{#if health}
			<p>
				Worker {health.worker_version} is running (protocol v{health.protocol_version},
				Python
				{health.python_version}){health.mock ? ' with mock adapters only' : ''}.
			</p>
		{:else if error}
			<p role="alert">Worker unavailable: {error}</p>
		{/if}
	</section>
</main>

<style>
	main {
		max-width: 48rem;
		margin: 2rem auto;
		padding: 0 1rem;
		font-family: system-ui, sans-serif;
		line-height: 1.5;
	}
</style>
