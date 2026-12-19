import { useCallback, useEffect, useRef, useState } from 'react';
import { useAuth } from '../lib/auth';
import { describeError, type Api } from '../lib/api';
import { responseCache } from '../lib/storage';
import { useOnline } from './useOnline';

export interface QueryState<T> {
	data: T | null;
	loading: boolean;
	refreshing: boolean;
	error: string | null;
	/** True when `data` came from the offline cache and could not be refreshed. */
	stale: boolean;
	storedAt: number | null;
	refetch: () => Promise<void>;
}

/**
 * Cached query (stale-while-revalidate). `key` must be unique per user-visible dataset and is
 * scoped to the signed-in subject so switching accounts never shows someone else's cache.
 */
export function useQuery<T>(
	key: string | null,
	fetcher: (api: Api) => Promise<T>,
	opts: { maxAgeMs?: number; enabled?: boolean } = {}
): QueryState<T> {
	const { api, subject } = useAuth();
	const online = useOnline();
	const [data, setData] = useState<T | null>(null);
	const [loading, setLoading] = useState(true);
	const [refreshing, setRefreshing] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [stale, setStale] = useState(false);
	const [storedAt, setStoredAt] = useState<number | null>(null);
	const fetcherRef = useRef(fetcher);
	useEffect(() => {
		fetcherRef.current = fetcher;
	});
	const scopedKey = key ? `${subject ?? 'anon'}:${key}` : null;
	const enabled = opts.enabled !== false && scopedKey != null;

	const run = useCallback(
		async (isRefresh: boolean) => {
			if (!enabled || !scopedKey) {
				setLoading(false);
				return;
			}
			if (isRefresh) setRefreshing(true);
			else setLoading(true);
			try {
				const result = await responseCache.swr<T>(
					scopedKey,
					() => fetcherRef.current(api),
					{
						maxAgeMs: isRefresh ? 0 : opts.maxAgeMs,
						online: online ?? undefined,
						onStale: (v, at) => {
							setData(v);
							setStoredAt(at);
							setLoading(false);
						}
					}
				);
				setData(result.value);
				setStale(result.stale);
				setStoredAt(result.storedAt);
				setError(null);
			} catch (e) {
				setError(describeError(e));
			} finally {
				setLoading(false);
				setRefreshing(false);
			}
		},
		[api, enabled, scopedKey, online, opts.maxAgeMs]
	);

	useEffect(() => {
		// Scheduled (not synchronous) so the effect itself never sets state.
		const handle = setTimeout(() => void run(false), 0);
		return () => clearTimeout(handle);
	}, [run]);

	// Re-validate when connectivity returns.
	const wasOnline = useRef(online);
	useEffect(() => {
		if (wasOnline.current === false && online) void run(true);
		wasOnline.current = online;
	}, [online, run]);

	return { data, loading, refreshing, error, stale, storedAt, refetch: () => run(true) };
}

/** Invalidate cached queries whose key starts with `prefix` (for the current subject). */
export function useInvalidate() {
	const { subject } = useAuth();
	return useCallback(
		(prefix: string) => responseCache.invalidate(`${subject ?? 'anon'}:${prefix}`),
		[subject]
	);
}
