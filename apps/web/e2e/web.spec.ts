import { expect, test } from '@playwright/test';

test('landing page shows mission and public projects', async ({ page }) => {
	await page.goto('/');
	await expect(page.getByRole('heading', { level: 1 })).toContainText(
		"Your dives, the reef's memory"
	);
	await expect(page.getByText('Privacy promise')).toBeVisible();
	await expect(page.getByRole('link', { name: 'Coral Watch Nusa' })).toBeVisible();
});

test('protected pages redirect anonymous visitors to login', async ({ page }) => {
	await page.goto('/me/passport');
	await expect(page).toHaveURL(/\/login\?return_to=%2Fme%2Fpassport/);
	await expect(page.getByTestId('login-oidc')).toBeVisible();
});

test('OIDC PKCE login with the dev persona reaches my dives and a dive page', async ({ page }) => {
	await page.goto('/login?return_to=%2Fdives%3Fmine%3D1');
	await page.getByTestId('persona-dev-diver').click();
	await expect(page).toHaveURL(/\/dives\?mine=1/);
	await expect(page.getByRole('heading', { level: 1 })).toContainText('My dives');
	await expect(page.getByText('Dana Diver')).toBeVisible();
	await page.getByRole('link', { name: /#142/ }).click();
	await expect(page).toHaveURL(/\/dives\/0193a5ee-0000-7000-8000-000000000070/);
	await expect(page.getByTestId('encounter-list')).toBeVisible();
	await expect(page.getByText('Chelonia mydas')).toBeVisible();
	// Dive #143 is PRIVATE: the owner sees it, an anonymous visitor gets 404 (not 403).
	await page.goto('/dives/0193a5ee-0000-7000-8000-000000000071');
	await expect(page.getByRole('heading', { level: 1 })).toContainText('#143');
	const ctx = await page.context().browser()!.newContext();
	const anon = await ctx.newPage();
	const res = await anon.goto('/dives/0193a5ee-0000-7000-8000-000000000071');
	expect(res?.status()).toBe(404);
	await ctx.close();
});

test('reviewer sees the review queue with match proposals', async ({ page }) => {
	await page.goto('/login?return_to=%2Freview');
	await page.getByTestId('persona-dev-reviewer').click();
	await expect(page).toHaveURL(/\/review/);
	await expect(page.getByRole('heading', { name: /Coral match proposals/ })).toBeVisible();
	await expect(page.getByText('COR-0001').first()).toBeVisible();
});

test('species page shows UNKNOWN for unsourced facts', async ({ page }) => {
	await page.goto('/species/0193a5ee-0000-7000-8000-000000000050');
	await expect(page.getByRole('heading', { level: 1 })).toContainText('Chelonia mydas');
	await expect(page.getByText('UNKNOWN').first()).toBeVisible();
});
