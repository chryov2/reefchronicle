import type {
	Api,
	BucketListItem,
	Dive,
	Encounter,
	EntityHistory,
	Identification,
	Impact,
	MediaAsset,
	Me,
	Page,
	Passport,
	Project,
	ReefEntity,
	Site,
	Taxon,
	TaxonWithFacts,
	TelemetryStream,
	Track
} from './api';
import { unwrap } from './api';

/** Follows `next_cursor` up to `maxPages` pages (lists are small on mobile). */
async function pages<T>(
	fetchPage: (cursor?: string) => Promise<Page<T>>,
	maxPages = 5
): Promise<T[]> {
	const out: T[] = [];
	let cursor: string | undefined;
	for (let i = 0; i < maxPages; i++) {
		const page = await fetchPage(cursor);
		out.push(...page.items);
		if (!page.next_cursor) break;
		cursor = page.next_cursor;
	}
	return out;
}

export const q = {
	me: (api: Api) => unwrap(api.GET('/me')) as Promise<Me>,
	myDives: (api: Api) =>
		pages<Dive>((cursor) =>
			unwrap(api.GET('/dives', { params: { query: { mine: true, limit: 100, cursor } } }))
		),
	dive: (api: Api, id: string) =>
		unwrap(api.GET('/dives/{id}', { params: { path: { id } } })) as Promise<Dive>,
	diveMedia: (api: Api, id: string) =>
		unwrap(
			api.GET('/dives/{id}/media', { params: { path: { id }, query: { limit: 100 } } })
		).then((p) => (p as Page<MediaAsset>).items),
	diveTelemetry: (api: Api, id: string) =>
		unwrap(
			api.GET('/dives/{id}/telemetry', { params: { path: { id }, query: { limit: 20 } } })
		).then((p) => (p as Page<TelemetryStream>).items),
	diveEncounters: (api: Api, diveId: string) =>
		pages<Encounter>((cursor) =>
			unwrap(
				api.GET('/encounters', {
					params: { query: { dive_id: diveId, limit: 100, cursor } }
				})
			)
		),
	encounter: (api: Api, id: string) =>
		unwrap(api.GET('/encounters/{id}', { params: { path: { id } } })) as Promise<Encounter>,
	encounterIdentifications: (api: Api, id: string) =>
		unwrap(api.GET('/encounters/{id}/identifications', { params: { path: { id } } })).then(
			(p) => (p as Page<Identification>).items
		),
	mediaEncounters: (api: Api, mediaId: string) =>
		pages<Encounter>((cursor) =>
			unwrap(
				api.GET('/encounters', {
					params: { query: { media_asset_id: mediaId, limit: 100, cursor } }
				})
			)
		),
	mediaTracks: (api: Api, mediaId: string) =>
		pages<Track>((cursor) =>
			unwrap(
				api.GET('/video-tracks', {
					params: { query: { media_asset_id: mediaId, limit: 100, cursor } }
				})
			)
		),
	myMedia: (api: Api) =>
		pages<MediaAsset>((cursor) =>
			unwrap(
				api.GET('/media-assets', { params: { query: { mine: true, limit: 100, cursor } } })
			)
		),
	mediaAsset: (api: Api, id: string) =>
		unwrap(api.GET('/media-assets/{id}', { params: { path: { id } } })) as Promise<MediaAsset>,
	derivativeUrl: (api: Api, id: string, derivative: 'THUMBNAIL' | 'PREVIEW_CLIP') =>
		unwrap(
			api.GET('/media-assets/{id}/derivatives/{derivative}/url', {
				params: { path: { id, derivative } }
			})
		).then((r) => (r as { url: string }).url),
	passport: (api: Api) => unwrap(api.GET('/me/passport')) as Promise<Passport>,
	impact: (api: Api) => unwrap(api.GET('/me/impact')) as Promise<Impact>,
	bucketList: (api: Api) =>
		pages<BucketListItem>((cursor) =>
			unwrap(api.GET('/me/bucket-list', { params: { query: { limit: 100, cursor } } }))
		),
	sites: (api: Api, search?: string) =>
		pages<Site>((cursor) =>
			unwrap(
				api.GET('/sites', {
					params: { query: { q: search || undefined, limit: 100, cursor } }
				})
			)
		),
	site: (api: Api, id: string) =>
		unwrap(api.GET('/sites/{id}', { params: { path: { id } } })) as Promise<Site>,
	taxa: (api: Api, search?: string) =>
		unwrap(api.GET('/taxa', { params: { query: { q: search || undefined, limit: 50 } } })).then(
			(p) => (p as Page<Taxon>).items
		),
	taxon: (api: Api, id: string) =>
		unwrap(api.GET('/taxa/{id}', { params: { path: { id } } })) as Promise<Taxon>,
	taxonFacts: (api: Api, id: string) =>
		unwrap(
			api.GET('/taxa/{id}/facts', { params: { path: { id } } })
		) as Promise<TaxonWithFacts>,
	reefEntities: (api: Api, projectId?: string) =>
		pages<ReefEntity>((cursor) =>
			unwrap(
				api.GET('/reef-entities', {
					params: { query: { project_id: projectId, limit: 100, cursor } }
				})
			)
		),
	entityHistory: (api: Api, id: string) =>
		unwrap(
			api.GET('/reef-entities/{id}/history', { params: { path: { id } } })
		) as Promise<EntityHistory>,
	projects: (api: Api) =>
		pages<Project>((cursor) =>
			unwrap(api.GET('/projects', { params: { query: { limit: 100, cursor } } }))
		),
	project: (api: Api, id: string) =>
		unwrap(api.GET('/projects/{id}', { params: { path: { id } } })) as Promise<Project>,
	projectImpact: (api: Api, id: string) =>
		unwrap(api.GET('/projects/{id}/impact', { params: { path: { id } } })) as Promise<Impact>,
	projectPlots: (api: Api, id: string) =>
		unwrap(
			api.GET('/projects/{id}/plots', { params: { path: { id }, query: { limit: 100 } } })
		).then(
			(p) =>
				(
					p as Page<{
						id: string;
						code: string;
						name: string;
						depth_min_m?: number;
						depth_max_m?: number;
						location_precision?: string;
					}>
				).items
		),
	organization: (api: Api, id: string) =>
		unwrap(api.GET('/organizations/{id}', { params: { path: { id } } })) as Promise<{
			id: string;
			name: string;
			donation_url?: string;
			website_url?: string;
			slug: string;
		}>
};

/** Fields a diver may edit from the phone (basic metadata only). */
export interface DiveEdit {
	site_name?: string;
	notes?: string;
	max_depth_m?: number | null;
	duration_s?: number | null;
	water_temp_c?: number | null;
	visibility_m?: number | null;
	buddies?: string[];
}

export function divePatchBody(dive: Dive, edit: DiveEdit): Record<string, unknown> {
	return { version: dive.version, ...edit };
}
