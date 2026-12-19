import { redirect } from '@sveltejs/kit';
import type { SessionUser } from './session';

/** Redirects anonymous visitors to the login page, preserving the destination. */
export function requireUser(user: SessionUser | null, pathname: string): SessionUser {
	if (!user) throw redirect(303, `/login?return_to=${encodeURIComponent(pathname)}`);
	return user;
}

export function hasRole(user: SessionUser | null, roles: string[], orgId?: string): boolean {
	if (!user) return false;
	if (user.global_role === 'ADMIN') return true;
	return user.memberships.some((m) => roles.includes(m.role) && (!orgId || m.org_id === orgId));
}

export const REVIEW_ROLES = ['REVIEWER', 'RESEARCHER', 'ORG_ADMIN'];
