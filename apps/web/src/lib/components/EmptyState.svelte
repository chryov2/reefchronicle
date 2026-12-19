<script lang="ts">
	import type { Snippet } from 'svelte';
	let {
		title,
		description,
		children,
		tone = 'neutral'
	}: {
		title: string;
		description?: string;
		children?: Snippet;
		tone?: 'neutral' | 'error';
	} = $props();
</script>

<div
	class="card border border-base-300 bg-base-100 {tone === 'error' ? 'border-error/40' : ''}"
	role={tone === 'error' ? 'alert' : undefined}
>
	<div class="card-body items-center text-center">
		<h3 class="card-title text-base">{title}</h3>
		{#if description}<p class="max-w-prose text-sm opacity-70">{description}</p>{/if}
		{#if children}<div class="card-actions mt-2">{@render children()}</div>{/if}
	</div>
</div>
