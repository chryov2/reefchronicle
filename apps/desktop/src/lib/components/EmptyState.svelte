<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';

	let {
		icon = 'dive',
		title,
		description,
		children,
		compact = false
	}: {
		icon?: Parameters<typeof Icon>[1]['name'];
		title: string;
		description?: string;
		children?: Snippet;
		compact?: boolean;
	} = $props();
</script>

<div class="empty" class:compact>
	<div class="glyph"><Icon name={icon} size={compact ? 22 : 32} /></div>
	<h3>{title}</h3>
	{#if description}<p class="muted">{description}</p>{/if}
	{#if children}<div class="actions">{@render children()}</div>{/if}
</div>

<style>
	.empty {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		text-align: center;
		gap: var(--space-2);
		padding: var(--space-6) var(--space-4);
		min-height: 14rem;
		color: var(--text);
	}
	.compact {
		min-height: 8rem;
		padding: var(--space-4);
	}
	.glyph {
		width: 3.5rem;
		height: 3.5rem;
		border-radius: 50%;
		display: grid;
		place-items: center;
		background: var(--accent-soft);
		color: var(--accent);
		margin-bottom: var(--space-2);
	}
	.compact .glyph {
		width: 2.5rem;
		height: 2.5rem;
	}
	p {
		max-width: 32rem;
		font-size: var(--text-sm);
	}
	.actions {
		display: flex;
		gap: var(--space-2);
		margin-top: var(--space-3);
		flex-wrap: wrap;
		justify-content: center;
	}
</style>
