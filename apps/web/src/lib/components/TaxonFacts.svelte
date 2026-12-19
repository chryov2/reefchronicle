<script lang="ts">
	import { FACT_FIELDS, formatDate } from '$lib/format';
	interface Fact {
		field: string;
		value_text?: string | null;
		source_provider: string;
		source_url?: string | null;
		license?: string | null;
		retrieved_at: string;
	}
	let {
		facts,
		attribution = []
	}: { facts: Fact[]; attribution?: { provider: string; credit?: string; license?: string }[] } =
		$props();
	const byField = $derived(new Map(facts.map((f) => [f.field, f])));
</script>

<dl class="divide-y divide-base-300">
	{#each FACT_FIELDS as f (f.key)}
		{@const fact = byField.get(f.key)}
		<div class="grid gap-1 py-2 sm:grid-cols-3">
			<dt class="text-sm font-medium">{f.label}</dt>
			<dd class="text-sm sm:col-span-2">
				{#if fact?.value_text}
					<p>{fact.value_text}</p>
					<p class="mt-0.5 text-xs opacity-60">
						Source: {#if fact.source_url}<a
								class="link"
								href={fact.source_url}
								rel="noopener"
								target="_blank">{fact.source_provider}</a
							>{:else}{fact.source_provider}{/if}
						· retrieved {formatDate(fact.retrieved_at)}{fact.license
							? ` · ${fact.license}`
							: ''}
					</p>
				{:else}
					<span class="badge badge-ghost badge-sm">UNKNOWN</span>
					<span class="ml-1 text-xs opacity-70"
						>No sourced value available. Nothing is guessed.</span
					>
				{/if}
			</dd>
		</div>
	{/each}
</dl>
{#if attribution.length}
	<p class="mt-3 text-xs opacity-60">
		Data: {attribution
			.map((a) => [a.provider, a.credit, a.license].filter(Boolean).join(' — '))
			.join(' · ')}
	</p>
{/if}
