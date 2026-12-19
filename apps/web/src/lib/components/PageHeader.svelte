<script lang="ts">
	import type { Snippet } from 'svelte';
	let {
		title,
		eyebrow,
		description,
		actions
	}: { title: string; eyebrow?: string; description?: string; actions?: Snippet } = $props();
</script>

<header class="mb-6 flex flex-wrap items-end justify-between gap-4">
	<div class="min-w-0">
		{#if eyebrow}<p class="text-xs font-semibold tracking-wide text-secondary uppercase">
				{eyebrow}
			</p>{/if}
		<h1 class="text-2xl font-bold tracking-tight sm:text-3xl">{title}</h1>
		{#if description}<p class="mt-1 max-w-prose text-sm opacity-70">{description}</p>{/if}
	</div>
	{#if actions}<div class="flex flex-wrap gap-2">{@render actions()}</div>{/if}
</header>
