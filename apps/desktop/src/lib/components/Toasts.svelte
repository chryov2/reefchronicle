<script lang="ts">
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';
</script>

<div class="toasts" aria-live="polite">
	{#each ui.toasts as toast (toast.id)}
		<div class="toast {toast.kind}" role={toast.kind === 'error' ? 'alert' : 'status'}>
			<span class="icon">
				{#if toast.kind === 'success'}<Icon name="check" />
				{:else if toast.kind === 'error' || toast.kind === 'warning'}<Icon name="warning" />
				{:else}<Icon name="info" />{/if}
			</span>
			<div class="grow">
				<div class="title">{toast.title}</div>
				{#if toast.detail}<div class="detail selectable">{toast.detail}</div>{/if}
			</div>
			<button
				class="btn btn-ghost btn-icon"
				onclick={() => ui.dismiss(toast.id)}
				aria-label="Dismiss"
			>
				<Icon name="x" size={14} />
			</button>
		</div>
	{/each}
</div>

<style>
	.toasts {
		position: fixed;
		right: var(--space-4);
		bottom: calc(var(--statusbar-height) + var(--space-4));
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		z-index: 100;
		width: min(26rem, calc(100vw - 2rem));
	}
	.toast {
		display: flex;
		gap: var(--space-3);
		align-items: flex-start;
		padding: var(--space-3);
		border-radius: var(--radius-lg);
		background: var(--bg-elevated);
		border: 1px solid var(--border);
		box-shadow: var(--shadow-md);
		border-left: 4px solid var(--info);
	}
	.toast.success {
		border-left-color: var(--success);
	}
	.toast.warning {
		border-left-color: var(--warning);
	}
	.toast.error {
		border-left-color: var(--danger);
	}
	.icon {
		margin-top: 2px;
		color: var(--text-muted);
	}
	.title {
		font-weight: 600;
		font-size: var(--text-sm);
	}
	.detail {
		font-size: var(--text-xs);
		color: var(--text-muted);
		margin-top: 2px;
		overflow-wrap: anywhere;
	}
</style>
