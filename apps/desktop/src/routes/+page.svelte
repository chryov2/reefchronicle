<script lang="ts">
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';

	onMount(() => {
		void goto('/dives', { replaceState: true });
	});
</script>

<div class="loading"><span class="spinner"></span></div>

<style>
	.loading {
		flex: 1;
		display: grid;
		place-items: center;
	}
</style>
