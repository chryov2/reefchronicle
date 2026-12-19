<script lang="ts">
	import type { Contribution } from '@reefchronicle/shared-types';
	import * as api from '$lib/api/reef';
	import { reef } from '$lib/state/reef.svelte';
	import { ui } from '$lib/state/ui.svelte';
	import Icon from './Icon.svelte';

	/** Citizen-science offer for one dive. Consent is explicit; nothing is shared by default. */
	let { diveId }: { diveId: string } = $props();

	let offers = $state<Contribution[]>([]);
	let busy = $state<string | null>(null);

	async function load() {
		try {
			offers = await api.offerContributions(diveId);
			if (!reef.loaded) void reef.refresh();
		} catch {
			offers = [];
		}
	}
	$effect(() => {
		void diveId;
		void load();
	});

	async function respond(c: Contribution, accept: boolean) {
		busy = c.id;
		try {
			const updated = await api.respondToContribution(c.id, accept);
			offers = offers.map((o) => (o.id === c.id ? updated : o));
			ui.toast(
				accept ? 'success' : 'info',
				accept ? 'Thank you for contributing' : 'Offer declined',
				accept
					? 'Your observations are marked for this project. They sync only when you enable sync; original video never uploads automatically.'
					: undefined
			);
		} catch (e) {
			ui.error(e, 'Could not record your choice');
		} finally {
			busy = null;
		}
	}
</script>

{#each offers as c (c.id)}
	{@const plot = reef.plot(c.plot_id)}
	<div class="offer" class:accepted={c.status === 'ACCEPTED'}>
		<Icon name="project" size={18} />
		<div class="grow">
			{#if c.status === 'OFFERED'}
				<strong>
					Your dive may contain observations from {plot
						? `Monitoring Plot ${plot.code}`
						: 'a monitored reef'}
					({c.project_name}). Would you like to contribute?
				</strong>
				<p class="small muted">
					Why: {c.reason ?? 'location overlap'}. This is a suggestion based on approximate
					surface position or the selected site; it is not proof you surveyed the plot.
				</p>
			{:else if c.status === 'ACCEPTED'}
				<strong>Contributing to {c.project_name}</strong>
				<p class="small muted">
					Consent given {c.consented_at ? new Date(c.consented_at).toLocaleString() : ''} ·
					{c.observation_ids.length} observation{c.observation_ids.length === 1
						? ''
						: 's'} included.
					{#if c.usage_note}Used by the project: {c.usage_note}{/if}
				</p>
			{:else}
				<span class="muted small"
					>{c.project_name}: {c.status.toLowerCase().replace('_', ' ')}</span
				>
			{/if}
		</div>
		{#if c.status === 'OFFERED' || c.status === 'DECLINED'}
			<button
				class="btn btn-sm btn-primary"
				onclick={() => respond(c, true)}
				disabled={busy === c.id}>Contribute</button
			>
		{/if}
		{#if c.status === 'OFFERED' || c.status === 'ACCEPTED'}
			<button
				class="btn btn-sm btn-ghost"
				onclick={() => respond(c, false)}
				disabled={busy === c.id}
			>
				{c.status === 'ACCEPTED' ? 'Withdraw' : 'Not now'}
			</button>
		{/if}
	</div>
{/each}

<style>
	.offer {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-3) var(--space-4);
		border-radius: var(--radius-lg);
		border: 1px solid var(--teal);
		background: var(--teal-soft);
		color: var(--text);
	}
	.offer.accepted {
		border-color: var(--success);
	}
	.small {
		font-size: var(--text-sm);
		margin-top: 2px;
	}
</style>
