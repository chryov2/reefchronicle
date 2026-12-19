import type { components, paths } from '@reefchronicle/api-client';
import createClient, { type Middleware } from 'openapi-fetch';
import { API_BASE_URL } from './config';

export type Schemas = components['schemas'];
export type Dive = Schemas['Dive'];
export type MediaAsset = Schemas['MediaAsset'];
export type Encounter = Schemas['Encounter'];
export type Track = Schemas['Track'];
export type Identification = Schemas['Identification'];
export type Taxon = Schemas['Taxon'];
export type TaxonWithFacts = Schemas['TaxonWithFacts'];
export type Fact = Schemas['Fact'];
export type ReefEntity = Schemas['ReefEntity'];
export type EntityHistory = Schemas['EntityHistory'];
export type Project = Schemas['Project'];
export type Site = Schemas['Site'];
export type Impact = Schemas['Impact'];
export type Passport = Schemas['Passport'];
export type PassportEntry = Schemas['PassportEntry'];
export type BucketListItem = Schemas['BucketListItem'];
export type Me = Schemas['Me'];
export type TelemetryStream = Schemas['TelemetryStream'];
export type Problem = Schemas['Problem'];
export type Organization = Schemas['Organization'];
export type VerificationState = Encounter['verification_state'];

export interface Page<T> {
	items: T[];
	next_cursor?: string | null;
}

/** RFC 9457 problem turned into a thrown error. */
export class ApiError extends Error {
	status: number;
	title: string;
	detail?: string;
	errors?: { field: string; message: string }[];
	/** On 409: the server's current record. */
	current?: unknown;
	constructor(status: number, problem?: Partial<Problem>, fallback = 'Request failed') {
		super(problem?.detail || problem?.title || `${fallback} (HTTP ${status})`);
		this.name = 'ApiError';
		this.status = status;
		this.title = problem?.title ?? fallback;
		this.detail = problem?.detail;
		this.errors = problem?.errors;
		this.current = problem?.current;
	}
	get isAuth() {
		return this.status === 401;
	}
	get isConflict() {
		return this.status === 409;
	}
	get isOffline() {
		return this.status === 0;
	}
}

export type TokenProvider = () => Promise<string | null>;

/** Reads a problem body when present; never throws. */
export async function problemFrom(res: Response): Promise<Partial<Problem> | undefined> {
	try {
		const text = await res.text();
		if (!text) return undefined;
		return JSON.parse(text) as Partial<Problem>;
	} catch {
		return undefined;
	}
}

/** Typed openapi-fetch client with bearer injection and problem→ApiError mapping. */
export function createApi(getToken: TokenProvider, baseUrl = API_BASE_URL) {
	const client = createClient<paths>({ baseUrl });
	const auth: Middleware = {
		async onRequest({ request }: { request: Request }) {
			const token = await getToken();
			if (token) request.headers.set('Authorization', `Bearer ${token}`);
			request.headers.set('Accept', 'application/json, application/problem+json');
			return request;
		}
	};
	client.use(auth);
	return client;
}

export type Api = ReturnType<typeof createApi>;

/**
 * Unwraps an openapi-fetch result: returns `data` or throws `ApiError`.
 * Network failures become `ApiError` with status 0 so the UI can treat them as offline.
 */
export async function unwrap<T>(
	call: Promise<{ data?: T; error?: unknown; response: Response }>
): Promise<T> {
	let r: { data?: T; error?: unknown; response: Response };
	try {
		r = await call;
	} catch (e) {
		throw new ApiError(0, {
			title: 'Offline',
			detail: e instanceof Error ? e.message : String(e)
		});
	}
	if (r.data !== undefined && r.response.ok) return r.data;
	if (r.response.status === 204) return undefined as T;
	const problem = (r.error ?? undefined) as Partial<Problem> | undefined;
	throw new ApiError(r.response.status, problem);
}

export function describeError(e: unknown): string {
	if (e instanceof ApiError) {
		if (e.isOffline) return 'You appear to be offline.';
		if (e.isAuth) return 'Please sign in again.';
		return e.detail ?? e.title;
	}
	return e instanceof Error ? e.message : String(e);
}
