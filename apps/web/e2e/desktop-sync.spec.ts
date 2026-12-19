import { expect, test } from '@playwright/test';

/**
 * Step 18 of the definition of completion: a dive synced from the desktop
 * (`pnpm test:e2e:desktop` writes its id) is visible on the web to its owner.
 * Skipped unless E2E_SYNCED_DIVE_ID is set.
 */
const diveId = process.env.E2E_SYNCED_DIVE_ID;

test.skip(!diveId, 'set E2E_SYNCED_DIVE_ID to a dive synced by the desktop e2e run');

test('desktop-synced dive renders on the web for its owner', async ({ page }) => {
	await page.goto(`/login?return_to=${encodeURIComponent(`/dives/${diveId}`)}`);
	await page.getByTestId('persona-dev-diver').click();
	await expect(page).toHaveURL(new RegExp(`/dives/${diveId}`));
	await expect(page.getByText('Chesterfield-Bellona (demo)').first()).toBeVisible();
	await expect(page.getByTestId('encounter-list')).toBeVisible();
	await page.screenshot({ path: 'test-results/desktop-synced-dive.png', fullPage: true });
	// The same dive is not visible anonymously (PRIVATE by default).
	const ctx = await page.context().browser()!.newContext();
	const anon = await ctx.newPage();
	const res = await anon.goto(`/dives/${diveId}`);
	expect(res?.status()).toBe(404);
	await ctx.close();
});
