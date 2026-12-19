import type { PageServerLoad } from './$types';
import { unwrap, unwrapOr } from '$lib/server/api';

export const load: PageServerLoad = async ({ locals, params }) => {
	const api = locals.api;
	const dive = unwrap(await api.GET('/dives/{id}', { params: { path: { id: params.id } } }));
	const [media, telemetry, encounters, owner, site] = await Promise.all([
		api
			.GET('/dives/{id}/media', { params: { path: { id: params.id }, query: { limit: 50 } } })
			.then((r) => unwrapOr(r, { items: [] })),
		api
			.GET('/dives/{id}/telemetry', {
				params: { path: { id: params.id }, query: { limit: 10 } }
			})
			.then((r) => unwrapOr(r, { items: [] })),
		api
			.GET('/encounters', { params: { query: { dive_id: params.id, limit: 200 } } })
			.then((r) => unwrapOr(r, { items: [] })),
		dive.owner_user_id
			? api
					.GET('/users/{id}', { params: { path: { id: dive.owner_user_id } } })
					.then((r) => r.data ?? null)
			: Promise.resolve(null),
		dive.site_id
			? api
					.GET('/sites/{id}', { params: { path: { id: dive.site_id } } })
					.then((r) => r.data ?? null)
			: Promise.resolve(null)
	]);
	// Identifications per encounter (current one first) and signed thumbnails where shared.
	const enriched = await Promise.all(
		encounters.items.map(async (e) => {
			const [idents, thumb] = await Promise.all([
				api
					.GET('/encounters/{id}/identifications', { params: { path: { id: e.id } } })
					.then((r) => r.data?.items ?? []),
				e.thumbnail_key && e.media_asset_id
					? api
							.GET('/media-assets/{id}/derivatives/{derivative}/url', {
								params: { path: { id: e.media_asset_id, derivative: 'THUMBNAIL' } }
							})
							.then((r) => r.data?.url ?? null)
					: Promise.resolve(null)
			]);
			return { ...e, identification: idents[0] ?? null, thumbnail_url: thumb };
		})
	);
	const mediaWithUrls = await Promise.all(
		media.items.map(async (m) => ({
			...m,
			thumbnail_url: m.thumbnail_key
				? await api
						.GET('/media-assets/{id}/derivatives/{derivative}/url', {
							params: { path: { id: m.id, derivative: 'THUMBNAIL' } }
						})
						.then((r) => r.data?.url ?? null)
				: null,
			preview_url: m.preview_key
				? await api
						.GET('/media-assets/{id}/derivatives/{derivative}/url', {
							params: { path: { id: m.id, derivative: 'PREVIEW_CLIP' } }
						})
						.then((r) => r.data?.url ?? null)
				: null
		}))
	);
	const isOwner = locals.user?.id === dive.owner_user_id;
	return {
		dive,
		media: mediaWithUrls,
		telemetry: telemetry.items,
		encounters: enriched,
		owner,
		site,
		isOwner
	};
};
