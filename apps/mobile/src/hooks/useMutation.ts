import { useCallback, useEffect, useRef, useState } from 'react';
import { useAuth } from '../lib/auth';
import { ApiError, describeError, type Api, type TokenProvider } from '../lib/api';
import type { QueuedMutation } from '../lib/cache';
import { API_BASE_URL } from '../lib/config';
import { mutationQueue } from '../lib/storage';
import { useOnline } from './useOnline';

/** Shape stored in the offline queue: enough to replay a JSON request. */
export interface QueuedRequest extends Record<string, unknown> {
	method: 'PATCH' | 'POST' | 'DELETE' | 'PUT';
	path: string;
	body?: unknown;
}

export async function replayRequest(
	getToken: TokenProvider,
	m: QueuedMutation,
	fetchImpl: typeof fetch = fetch,
	baseUrl = API_BASE_URL
): Promise<void> {
	const p = m.payload as QueuedRequest;
	const token = await getToken();
	let res: Response;
	try {
		res = await fetchImpl(`${baseUrl}${p.path}`, {
			method: p.method,
			headers: {
				'Content-Type': 'application/json',
				Accept: 'application/json, application/problem+json',
				...(token ? { Authorization: `Bearer ${token}` } : {})
			},
			body: p.body == null ? undefined : JSON.stringify(p.body)
		});
	} catch (e) {
		throw new ApiError(0, {
			title: 'Offline',
			detail: e instanceof Error ? e.message : String(e)
		});
	}
	if (!res.ok) {
		let problem: Record<string, unknown> | undefined;
		try {
			problem = (await res.json()) as Record<string, unknown>;
		} catch {
			/* no body */
		}
		throw new ApiError(res.status, problem as never);
	}
}

export const isTransientError = (e: unknown) =>
	e instanceof ApiError ? e.isOffline || e.status === 429 || e.status >= 500 : true;

/**
 * Runs a mutation; when offline (or on a network failure) it is queued and replayed later.
 * Returns `{ queued: true }` in that case so the UI can say "will sync when online".
 */
export function useMutation<TArgs, TResult>(
	run: (api: Api, args: TArgs) => Promise<TResult>,
	queueAs?: (args: TArgs) => QueuedRequest
) {
	const { api } = useAuth();
	const online = useOnline();
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);

	const mutate = useCallback(
		async (args: TArgs): Promise<{ result?: TResult; queued: boolean }> => {
			setBusy(true);
			setError(null);
			try {
				if (online === false && queueAs) {
					await mutationQueue.enqueue('request', queueAs(args));
					return { queued: true };
				}
				const result = await run(api, args);
				return { result, queued: false };
			} catch (e) {
				if (e instanceof ApiError && e.isOffline && queueAs) {
					await mutationQueue.enqueue('request', queueAs(args));
					return { queued: true };
				}
				setError(describeError(e));
				throw e;
			} finally {
				setBusy(false);
			}
		},
		[api, online, run, queueAs]
	);

	return { mutate, busy, error };
}

/** Replays the offline queue whenever connectivity returns. Mount once near the root. */
export function useQueueReplay() {
	const { getToken, status } = useAuth();
	const online = useOnline();
	const [pending, setPending] = useState(0);
	const [lastResult, setLastResult] = useState<{ applied: number; rejected: number } | null>(
		null
	);
	const running = useRef(false);

	const refreshCount = useCallback(
		async () => setPending((await mutationQueue.list()).length),
		[]
	);

	useEffect(() => {
		let active = true;
		mutationQueue.list().then((l) => active && setPending(l.length));
		return () => {
			active = false;
		};
	}, []);

	useEffect(() => {
		if (!online || status !== 'signedIn' || running.current) return;
		running.current = true;
		(async () => {
			try {
				const r = await mutationQueue.replay(
					(m) => replayRequest(getToken, m),
					isTransientError
				);
				if (r.applied.length || r.rejected.length) {
					setLastResult({ applied: r.applied.length, rejected: r.rejected.length });
				}
				setPending(r.remaining);
			} finally {
				running.current = false;
			}
		})();
	}, [online, status, getToken]);

	return { pending, lastResult, refreshCount };
}
