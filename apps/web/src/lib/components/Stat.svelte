<script lang="ts">
	let { label, value, hint }: { label: string; value: string | number; hint?: string } = $props();
</script>

<div class="rounded-box border border-base-300 bg-base-100 p-4">
	<div class="text-xs font-medium tracking-wide uppercase opacity-60">{label}</div>
	<div class="mt-1 text-2xl font-bold tabular-nums">{value}</div>
	{#if hint}<div class="mt-1 text-xs opacity-60">{hint}</div>{/if}
</div>
