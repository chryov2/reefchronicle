import type { ApiClient } from '@reefchronicle/api-client';
import type { SessionUser } from '$lib/server/session';

declare global {
	namespace App {
		interface Locals {
			/** Signed-in user (from the session cookie), or null. */
			user: SessionUser | null;
			/** Typed API client carrying the user's bearer token when signed in. */
			api: ApiClient;
			/** Theme chosen by the visitor (cookie), used for SSR. */
			theme: 'reef-light' | 'reef-dark' | null;
		}
		interface PageData {
			user?: SessionUser | null;
		}
	}
}

export {};
