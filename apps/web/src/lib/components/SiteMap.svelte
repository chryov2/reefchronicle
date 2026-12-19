<script lang="ts">
	import { onMount } from 'svelte';
	import 'leaflet/dist/leaflet.css';

	interface SitePoint {
		id: string;
		name: string;
		latitude?: number | null;
		longitude?: number | null;
		location_precision?: string | null;
		region?: string | null;
	}
	let { sites, focus = null }: { sites: SitePoint[]; focus?: string | null } = $props();
	let el: HTMLDivElement;

	onMount(() => {
		let map: import('leaflet').Map | null = null;
		void (async () => {
			const L = await import('leaflet');
			map = L.map(el, { scrollWheelZoom: false }).setView([0, 120], 2);
			L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
				maxZoom: 18,
				attribution:
					'&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a> contributors'
			}).addTo(map);
			const bounds: [number, number][] = [];
			for (const s of sites) {
				if (s.latitude == null || s.longitude == null) continue;
				const approx = s.location_precision === 'APPROXIMATE';
				const layer = approx
					? L.circle([s.latitude, s.longitude], {
							radius: 6000,
							color: '#2a8c8a',
							fillOpacity: 0.15
						})
					: L.circleMarker([s.latitude, s.longitude], {
							radius: 8,
							color: '#1769aa',
							fillOpacity: 0.7
						});
				layer
					.addTo(map)
					.bindPopup(
						`<strong>${s.name}</strong><br>${s.region ?? ''}<br><em>${approx ? 'Approximate position' : 'Position as shared'}</em>`
					);
				bounds.push([s.latitude, s.longitude]);
				if (focus === s.id) layer.openPopup();
			}
			if (bounds.length) map.fitBounds(bounds, { padding: [40, 40], maxZoom: 10 });
		})();
		return () => map?.remove();
	});
</script>

<div
	bind:this={el}
	class="h-[28rem] w-full rounded-box border border-base-300"
	role="region"
	aria-label="Dive site map"
></div>
