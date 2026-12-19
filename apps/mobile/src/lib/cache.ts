/**
 * Offline cache: stale-while-revalidate for GET responses plus a queue of mutations that are
 * replayed when connectivity returns. Storage is injected (AsyncStorage at runtime, an in-memory
 * map in tests). Entries are small JSON documents; media never lives here.
 */

export interface KeyValueStorage {
	getItem(key: string): Promise<string | null>;
	setItem(key: string, value: string): Promise<void>;
	removeItem(key: string): Promise<void>;
	getAllKeys(): Promise<readonly string[]>;
}

export interface CacheEntry<T> {
	value: T;
	storedAt: number;
}

const PREFIX = 'rc.cache.';
const QUEUE_KEY = 'rc.mutations';

export class ResponseCache {
	constructor(
		private storage: KeyValueStorage,
		private now: () => number = Date.now
	) {}

	async get<T>(key: string): Promise<CacheEntry<T> | null> {
		try {
			const raw = await this.storage.getItem(PREFIX + key);
			return raw ? (JSON.parse(raw) as CacheEntry<T>) : null;
		} catch {
			return null;
		}
	}

	async set<T>(key: string, value: T): Promise<void> {
		const entry: CacheEntry<T> = { value, storedAt: this.now() };
		await this.storage.setItem(PREFIX + key, JSON.stringify(entry));
	}

	async invalidate(prefix: string): Promise<number> {
		const keys = (await this.storage.getAllKeys()).filter((k) => k.startsWith(PREFIX + prefix));
		await Promise.all(keys.map((k) => this.storage.removeItem(k)));
		return keys.length;
	}

	async clear(): Promise<void> {
		await this.invalidate('');
		await this.storage.removeItem(QUEUE_KEY);
	}

	/**
	 * Stale-while-revalidate: returns the cached value immediately through `onStale`, then the
	 * fresh value. When `fetcher` fails and a cached value exists, the cached value is returned
	 * and `stale` is true. Freshness within `maxAgeMs` skips the network call entirely.
	 */
	async swr<T>(
		key: string,
		fetcher: () => Promise<T>,
		opts: {
			maxAgeMs?: number;
			onStale?: (v: T, storedAt: number) => void;
			online?: boolean;
		} = {}
	): Promise<{ value: T; stale: boolean; storedAt: number }> {
		const cached = await this.get<T>(key);
		if (cached) opts.onStale?.(cached.value, cached.storedAt);
		const fresh =
			cached && opts.maxAgeMs != null && this.now() - cached.storedAt < opts.maxAgeMs;
		if (fresh || opts.online === false) {
			if (cached) return { value: cached.value, stale: !fresh, storedAt: cached.storedAt };
		}
		try {
			const value = await fetcher();
			await this.set(key, value);
			return { value, stale: false, storedAt: this.now() };
		} catch (e) {
			if (cached) return { value: cached.value, stale: true, storedAt: cached.storedAt };
			throw e;
		}
	}
}

export interface QueuedMutation {
	id: string;
	kind: string;
	/** Opaque payload the replayer understands (method, path, body, base version). */
	payload: Record<string, unknown>;
	queuedAt: number;
	attempts: number;
	lastError?: string;
}

export type Replayer = (m: QueuedMutation) => Promise<void>;

/** FIFO queue of offline mutations; replay is idempotent through the API's `version` checks. */
export class MutationQueue {
	constructor(
		private storage: KeyValueStorage,
		private now: () => number = Date.now
	) {}

	async list(): Promise<QueuedMutation[]> {
		try {
			const raw = await this.storage.getItem(QUEUE_KEY);
			return raw ? (JSON.parse(raw) as QueuedMutation[]) : [];
		} catch {
			return [];
		}
	}

	private async save(items: QueuedMutation[]) {
		await this.storage.setItem(QUEUE_KEY, JSON.stringify(items));
	}

	async enqueue(
		kind: string,
		payload: Record<string, unknown>,
		id = uuid()
	): Promise<QueuedMutation> {
		const items = await this.list();
		const m: QueuedMutation = { id, kind, payload, queuedAt: this.now(), attempts: 0 };
		items.push(m);
		await this.save(items);
		return m;
	}

	async remove(id: string): Promise<void> {
		await this.save((await this.list()).filter((m) => m.id !== id));
	}

	/**
	 * Replays queued mutations in order. Stops at the first network failure (keeps order);
	 * drops mutations the server rejects permanently (4xx other than 429) and reports them.
	 */
	async replay(
		replayer: Replayer,
		isTransient: (e: unknown) => boolean
	): Promise<{
		applied: string[];
		rejected: { id: string; error: string }[];
		remaining: number;
	}> {
		const applied: string[] = [];
		const rejected: { id: string; error: string }[] = [];
		let items = await this.list();
		while (items.length > 0) {
			const m = items[0]!;
			try {
				await replayer(m);
				applied.push(m.id);
				items = items.slice(1);
				await this.save(items);
			} catch (e) {
				const msg = e instanceof Error ? e.message : String(e);
				if (isTransient(e)) {
					items[0] = { ...m, attempts: m.attempts + 1, lastError: msg };
					await this.save(items);
					break;
				}
				rejected.push({ id: m.id, error: msg });
				items = items.slice(1);
				await this.save(items);
			}
		}
		return { applied, rejected, remaining: items.length };
	}
}

export function uuid(): string {
	const c = globalThis.crypto as Crypto | undefined;
	if (c?.randomUUID) return c.randomUUID();
	// Fallback: RFC 4122 v4 from Math.random (tests / old runtimes only).
	return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (ch) => {
		const r = (Math.random() * 16) | 0;
		return (ch === 'x' ? r : (r & 0x3) | 0x8).toString(16);
	});
}

/** In-memory storage for tests and web fallbacks. */
export class MemoryStorage implements KeyValueStorage {
	map = new Map<string, string>();
	async getItem(key: string) {
		return this.map.get(key) ?? null;
	}
	async setItem(key: string, value: string) {
		this.map.set(key, value);
	}
	async removeItem(key: string) {
		this.map.delete(key);
	}
	async getAllKeys() {
		return [...this.map.keys()];
	}
}
