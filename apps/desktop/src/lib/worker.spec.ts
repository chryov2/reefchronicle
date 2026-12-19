import { describe, expect, it } from 'vitest';
import { checkWorkerHealth } from './worker';

const health = {
	status: 'ok',
	worker_version: '0.1.0',
	protocol_version: 1,
	python_version: '3.13.5',
	mock: true
};

describe('checkWorkerHealth', () => {
	it('invokes the worker_health command and validates the payload', async () => {
		const calls: string[] = [];
		const result = await checkWorkerHealth(async (command) => {
			calls.push(command);
			return health;
		});
		expect(calls).toEqual(['worker_health']);
		expect(result).toEqual(health);
	});

	it('rejects payloads from an incompatible worker', async () => {
		await expect(
			checkWorkerHealth(async () => ({ ...health, protocol_version: 2 }))
		).rejects.toThrow();
	});
});
