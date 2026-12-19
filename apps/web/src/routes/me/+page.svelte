<script lang="ts">
	import { enhance } from '$app/forms';
	import type { PageProps } from './$types';
	import PageHeader from '$lib/components/PageHeader.svelte';
	import { VISIBILITY_LABELS, formatDate } from '$lib/format';
	let { data, form }: PageProps = $props();
</script>

<svelte:head><title>Profile · ReefChronicle</title></svelte:head>
<PageHeader title={data.me.display_name} eyebrow="Profile" description={data.me.email} />

<div class="grid gap-6 lg:grid-cols-3">
	<form
		method="POST"
		action="?/profile"
		use:enhance
		class="card border border-base-300 bg-base-100 lg:col-span-2"
	>
		<div class="card-body gap-4">
			<h2 class="card-title text-base">Public profile</h2>
			{#if form?.error}<div class="alert alert-error text-sm" role="alert">
					{form.error}
				</div>{/if}
			{#if form?.ok}<div class="alert alert-success text-sm" role="status">
					Profile saved.
				</div>{/if}
			<input type="hidden" name="version" value={data.me.version} />
			<label class="form-control">
				<span class="label-text mb-1 text-xs font-semibold uppercase opacity-70"
					>Display name</span
				>
				<input
					class="input input-bordered w-full"
					name="display_name"
					value={data.me.display_name}
					required
					minlength="2"
				/>
			</label>
			<label class="form-control">
				<span class="label-text mb-1 text-xs font-semibold uppercase opacity-70"
					>Profile visibility</span
				>
				<select
					class="select select-bordered w-full"
					name="profile_visibility"
					value={data.me.profile_visibility}
				>
					{#each ['PRIVATE', 'ORGANIZATION_ONLY', 'PUBLIC'] as v (v)}
						<option value={v}>{VISIBILITY_LABELS[v]}</option>
					{/each}
				</select>
			</label>
			<div class="card-actions justify-end">
				<button class="btn btn-primary">Save</button>
			</div>
		</div>
	</form>
	<aside class="space-y-4">
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold">Memberships</h2>
				{#if data.me.memberships?.length}
					<ul class="mt-2 space-y-1 text-sm">
						{#each data.me.memberships as m (m.org_id)}
							<li>
								<a class="link link-primary" href="/orgs/{m.org_slug}"
									>{m.org_name}</a
								> <span class="badge badge-ghost badge-xs">{m.role}</span>
							</li>
						{/each}
					</ul>
				{:else}
					<p class="mt-2 text-sm opacity-70">
						You are not a member of any organization. Dive shops and conservation groups
						can invite you.
					</p>
				{/if}
			</div>
		</div>
		<div class="card border border-base-300 bg-base-100">
			<div class="card-body p-4">
				<h2 class="text-sm font-semibold">Recent dives</h2>
				{#if data.recentDives.length === 0}
					<p class="mt-2 text-sm opacity-70">
						No synchronized dives yet. Sync from the desktop app.
					</p>
				{:else}
					<ul class="mt-2 space-y-1 text-sm">
						{#each data.recentDives as d (d.id)}
							<li>
								<a class="link-hover" href="/dives/{d.id}"
									>#{d.dive_number ?? '—'} {d.site_name ?? 'Unnamed site'}</a
								> <span class="opacity-60">{formatDate(d.started_at)}</span>
							</li>
						{/each}
					</ul>
				{/if}
				<a class="link link-primary mt-2 text-sm" href="/dives?mine=1">All my dives</a>
			</div>
		</div>
	</aside>
</div>
