import { z } from 'zod';
import {
	VERIFICATION_STATES,
	VISIBILITY_LEVELS,
	WORKER_PROTOCOL_VERSION,
	type VerificationState,
	type Visibility,
	type WorkerHealth
} from '@reefchronicle/shared-types';

export const verificationStateSchema = z.enum(
	VERIFICATION_STATES
) satisfies z.ZodType<VerificationState>;

export const visibilitySchema = z.enum(VISIBILITY_LEVELS) satisfies z.ZodType<Visibility>;

/** Validates the payload the desktop host returns from the local AI worker. */
export const workerHealthSchema = z.object({
	status: z.literal('ok'),
	worker_version: z.string().min(1),
	protocol_version: z.literal(WORKER_PROTOCOL_VERSION),
	python_version: z.string().min(1),
	mock: z.boolean()
}) satisfies z.ZodType<WorkerHealth>;
