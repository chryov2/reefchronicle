<script lang="ts">
	import { page } from '$app/state';
	let { nextCursor }: { nextCursor?: string | null } = $props();
	const next = $derived.by(() => {
		if (!nextCursor) return null;
		const u = new URL(page.url);
		u.searchParams.set('cursor', nextCursor);
		return u.pathname + u.search;
	});
	const hasPrev = $derived(page.url.searchParams.has('cursor'));
	const first = $derived.by(() => {
		const u = new URL(page.url);
		u.searchParams.delete('cursor');
		return u.pathname + u.search;
	});
</script>

{#if next || hasPrev}
	<nav class="mt-6 flex justify-between" aria-label="Pagination">
		{#if hasPrev}<a class="btn btn-sm" href={first}>First page</a>{:else}<span></span>{/if}
		{#if next}<a class="btn btn-sm btn-primary" href={next}>Next page →</a>{/if}
	</nav>
{/if}
