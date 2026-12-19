import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import { isExpiring, seal, unseal, type Session } from './session';

const k = createHash('sha256').update('test-secret').digest();
const other = createHash('sha256').update('other').digest();

const session: Session = {
	access_token: 'at',
	refresh_token: 'rt',
	expires_at: 1_800_000_000,
	user: { id: 'u1', email: 'a@b.c', display_name: 'A', global_role: 'USER', memberships: [] }
};

describe('session cookie sealing', () => {
	it('round-trips and is opaque', () => {
		const token = seal(session, k);
		expect(token.startsWith('v1.')).toBe(true);
		expect(token).not.toContain('at');
		expect(unseal<Session>(token, k)).toEqual(session);
	});
	it('rejects tampering and wrong keys', () => {
		const token = seal(session, k);
		expect(unseal(token, other)).toBeNull();
		const [v, iv, ct, tag] = token.split('.');
		const flipped = ct![0] === 'A' ? 'B' + ct!.slice(1) : 'A' + ct!.slice(1);
		expect(unseal([v, iv, flipped, tag].join('.'), k)).toBeNull();
		expect(unseal('garbage', k)).toBeNull();
		expect(unseal(undefined, k)).toBeNull();
	});
	it('flags tokens that expire within a minute', () => {
		expect(isExpiring(session, session.expires_at - 120)).toBe(false);
		expect(isExpiring(session, session.expires_at - 30)).toBe(true);
	});
});
