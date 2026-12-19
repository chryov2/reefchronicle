import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/** Error shape returned by every Rust command (`AppError`). */
export class ApiError extends Error {
	code: string;
	constructor(code: string, message: string) {
		super(message);
		this.name = 'ApiError';
		this.code = code;
	}
}

export type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

function toApiError(e: unknown): ApiError {
	if (e instanceof ApiError) return e;
	if (e && typeof e === 'object' && 'code' in e && 'message' in e) {
		const { code, message } = e as { code: unknown; message: unknown };
		return new ApiError(String(code), String(message));
	}
	if (typeof e === 'string') return new ApiError('internal', e);
	if (e instanceof Error) return new ApiError('internal', e.message);
	return new ApiError('internal', 'Unknown error');
}

/** Calls a Tauri command and normalizes failures into `ApiError`. */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
	try {
		return await invoke<T>(command, args);
	} catch (e) {
		throw toApiError(e);
	}
}

/** Whether we are running inside the Tauri webview (false in vitest / plain browser). */
export function isTauri(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** Subscribes to a host event; returns an unsubscribe function. Safe outside Tauri. */
export function onEvent<T>(name: string, handler: (payload: T) => void): () => void {
	if (!isTauri()) return () => {};
	let unlisten: UnlistenFn | null = null;
	let cancelled = false;
	listen<T>(name, (event) => handler(event.payload)).then((fn) => {
		if (cancelled) fn();
		else unlisten = fn;
	});
	return () => {
		cancelled = true;
		unlisten?.();
	};
}

export { toApiError };
