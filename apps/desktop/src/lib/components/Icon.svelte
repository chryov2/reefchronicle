<script lang="ts">
	/** Minimal inline icon set (stroke icons, currentColor). */
	let {
		name,
		size = 16,
		label
	}: {
		name:
			| 'dive'
			| 'film'
			| 'image'
			| 'plus'
			| 'import'
			| 'folder'
			| 'play'
			| 'pause'
			| 'step-back'
			| 'step-forward'
			| 'fullscreen'
			| 'volume'
			| 'mute'
			| 'jobs'
			| 'settings'
			| 'sun'
			| 'moon'
			| 'monitor'
			| 'check'
			| 'x'
			| 'warning'
			| 'info'
			| 'link'
			| 'trash'
			| 'refresh'
			| 'chevron-left'
			| 'chevron-right'
			| 'chevron-down'
			| 'search'
			| 'reveal'
			| 'passport'
			| 'project'
			| 'site'
			| 'clock'
			| 'depth'
			| 'temp'
			| 'camera'
			| 'gps'
			| 'copy'
			| 'droplet'
			| 'box'
			| 'note';
		size?: number;
		label?: string;
	} = $props();
</script>

<svg
	style:width="{size / 16}rem"
	style:height="{size / 16}rem"
	style:flex="none"
	viewBox="0 0 24 24"
	fill="none"
	stroke="currentColor"
	stroke-width="1.8"
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden={label ? undefined : true}
	role={label ? 'img' : undefined}
	aria-label={label}
>
	{#if name === 'droplet'}
		<path d="M12 3s6 6.5 6 11a6 6 0 0 1-12 0c0-4.5 6-11 6-11z" /><path
			d="M9 14a3 3 0 0 0 3 3"
		/>
	{:else if name === 'box'}
		<rect x="4" y="6" width="16" height="12" rx="1" stroke-dasharray="3 2" /><path
			d="M4 6h0M20 18h0"
		/>
	{:else if name === 'note'}
		<path d="M5 4h14v11l-5 5H5z" /><path d="M14 20v-5h5M8 9h8M8 13h5" />
	{:else if name === 'dive'}
		<path d="M3 12c2.5-3 5-3 7.5 0s5 3 7.5 0 3-2 3-2" /><path
			d="M3 17c2.5-3 5-3 7.5 0s5 3 7.5 0 3-2 3-2"
		/><circle cx="18" cy="6" r="2" />
	{:else if name === 'film'}
		<rect x="3" y="4" width="18" height="16" rx="2" /><path
			d="M7 4v16M17 4v16M3 9h4M3 15h4M17 9h4M17 15h4"
		/>
	{:else if name === 'image'}
		<rect x="3" y="4" width="18" height="16" rx="2" /><circle cx="9" cy="10" r="2" /><path
			d="m21 16-5-5-8 8"
		/>
	{:else if name === 'plus'}
		<path d="M12 5v14M5 12h14" />
	{:else if name === 'import'}
		<path d="M12 3v12m0 0 4-4m-4 4-4-4" /><path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
	{:else if name === 'folder'}
		<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
	{:else if name === 'play'}
		<path d="M7 5v14l12-7z" fill="currentColor" stroke="none" />
	{:else if name === 'pause'}
		<rect x="6" y="5" width="4" height="14" fill="currentColor" stroke="none" /><rect
			x="14"
			y="5"
			width="4"
			height="14"
			fill="currentColor"
			stroke="none"
		/>
	{:else if name === 'step-back'}
		<path d="M19 5v14L9 12z" fill="currentColor" stroke="none" /><path d="M6 5v14" />
	{:else if name === 'step-forward'}
		<path d="M5 5v14l10-7z" fill="currentColor" stroke="none" /><path d="M18 5v14" />
	{:else if name === 'fullscreen'}
		<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />
	{:else if name === 'volume'}
		<path d="M4 10v4h4l5 4V6l-5 4z" /><path d="M16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11" />
	{:else if name === 'mute'}
		<path d="M4 10v4h4l5 4V6l-5 4z" /><path d="m16 9 5 6m0-6-5 6" />
	{:else if name === 'jobs'}
		<circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />
	{:else if name === 'settings'}
		<circle cx="12" cy="12" r="3" /><path
			d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"
		/>
	{:else if name === 'sun'}
		<circle cx="12" cy="12" r="4" /><path
			d="M12 2v2m0 16v2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M2 12h2m16 0h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"
		/>
	{:else if name === 'moon'}
		<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z" />
	{:else if name === 'monitor'}
		<rect x="3" y="4" width="18" height="12" rx="2" /><path d="M8 20h8M12 16v4" />
	{:else if name === 'check'}
		<path d="m5 12 5 5L20 7" />
	{:else if name === 'x'}
		<path d="M6 6l12 12M18 6 6 18" />
	{:else if name === 'warning'}
		<path d="M12 3 2 21h20z" /><path d="M12 9v5m0 3h.01" />
	{:else if name === 'info'}
		<circle cx="12" cy="12" r="9" /><path d="M12 11v5m0-8h.01" />
	{:else if name === 'link'}
		<path d="M10 13a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1 1" /><path
			d="M14 11a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l1-1"
		/>
	{:else if name === 'trash'}
		<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" />
	{:else if name === 'refresh'}
		<path d="M21 12a9 9 0 1 1-3-6.7" /><path d="M21 3v6h-6" />
	{:else if name === 'chevron-left'}
		<path d="m15 6-6 6 6 6" />
	{:else if name === 'chevron-right'}
		<path d="m9 6 6 6-6 6" />
	{:else if name === 'chevron-down'}
		<path d="m6 9 6 6 6-6" />
	{:else if name === 'search'}
		<circle cx="11" cy="11" r="7" /><path d="m20 20-4-4" />
	{:else if name === 'reveal'}
		<path d="M14 4h6v6M20 4l-9 9" /><path
			d="M19 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h5"
		/>
	{:else if name === 'passport'}
		<rect x="4" y="3" width="16" height="18" rx="2" /><circle cx="12" cy="10" r="3" /><path
			d="M8 17h8"
		/>
	{:else if name === 'project'}
		<path d="M3 6h7l2 2h9v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /><path d="M8 13h8" />
	{:else if name === 'site'}
		<path d="M12 21s7-6.5 7-12a7 7 0 1 0-14 0c0 5.5 7 12 7 12z" /><circle
			cx="12"
			cy="9"
			r="2.5"
		/>
	{:else if name === 'clock'}
		<circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />
	{:else if name === 'depth'}
		<path d="M12 3v15m0 0-4-4m4 4 4-4" /><path d="M4 21h16" />
	{:else if name === 'temp'}
		<path d="M10 4a2 2 0 1 1 4 0v9a4 4 0 1 1-4 0z" /><circle
			cx="12"
			cy="17"
			r="1.5"
			fill="currentColor"
		/>
	{:else if name === 'camera'}
		<path d="M4 8h3l2-3h6l2 3h3v11H4z" /><circle cx="12" cy="13" r="3.5" />
	{:else if name === 'gps'}
		<circle cx="12" cy="12" r="3" /><path d="M12 2v3m0 14v3M2 12h3m14 0h3" /><circle
			cx="12"
			cy="12"
			r="8"
		/>
	{:else if name === 'copy'}
		<rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V5a1 1 0 0 1 1-1h10" />
	{/if}
</svg>
