<script lang="ts">
	import { verificationMeta } from '$lib/format';
	let { state, size = 'sm' }: { state: string | null | undefined; size?: 'xs' | 'sm' | 'md' } =
		$props();
	const meta = $derived(verificationMeta(state));
</script>

<span class="badge badge-{size} {meta.cls} whitespace-nowrap" title={meta.hint}>{meta.label}</span>
