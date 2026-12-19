import { describe, expect, it } from 'vitest';
import { DEFAULT_VISIBILITY } from '@reefchronicle/shared-types';
import { verificationStateSchema, visibilitySchema, workerHealthSchema } from './index';

const health = {
	status: 'ok',
	worker_version: '0.1.0',
	protocol_version: 1,
	python_version: '3.13.5',
	mock: true
};

describe('workerHealthSchema', () => {
	it('accepts a v1 health payload', () => {
		expect(workerHealthSchema.parse(health)).toEqual(health);
	});

	it('rejects other protocol versions and malformed payloads', () => {
		expect(workerHealthSchema.safeParse({ ...health, protocol_version: 2 }).success).toBe(
			false
		);
		expect(workerHealthSchema.safeParse({ ...health, status: 'degraded' }).success).toBe(false);
		expect(workerHealthSchema.safeParse(null).success).toBe(false);
	});
});

describe('domain enums', () => {
	it('starts AI output unverified and accepts only known states', () => {
		expect(verificationStateSchema.parse('AI_UNVERIFIED')).toBe('AI_UNVERIFIED');
		expect(verificationStateSchema.safeParse('VERIFIED').success).toBe(false);
	});

	it('defaults to private visibility', () => {
		expect(visibilitySchema.parse(DEFAULT_VISIBILITY)).toBe('PRIVATE');
		expect(visibilitySchema.safeParse('public').success).toBe(false);
	});
});
