import { invoke } from '@tauri-apps/api/core';
import type { WorkerHealth } from '@reefchronicle/shared-types';
import { workerHealthSchema } from '@reefchronicle/validation';

type Invoke = (command: string) => Promise<unknown>;

/**
 * Asks the Rust host to run a health round-trip with the local AI worker.
 * Only small JSON control payloads reach the frontend: never frames or video data.
 */
export async function checkWorkerHealth(call: Invoke = invoke): Promise<WorkerHealth> {
	return workerHealthSchema.parse(await call('worker_health'));
}
