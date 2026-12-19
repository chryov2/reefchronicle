import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';

/** WCAG 2.1 A/AA automated checks (axe-core) on public pages in light and dark themes. */
const pages = ['/', '/login', '/species', '/projects', '/reef', '/sites'];

for (const scheme of ['light', 'dark'] as const) {
	test.describe(`${scheme} theme`, () => {
		test.use({ colorScheme: scheme });
		for (const path of pages) {
			test(`no WCAG A/AA violations on ${path}`, async ({ page }) => {
				await page.goto(path);
				await page.waitForLoadState('networkidle');
				const results = await new AxeBuilder({ page })
					.withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
					// Map tiles are third-party imagery outside our control.
					.exclude('.leaflet-tile-pane')
					.analyze();
				const summary = results.violations.map(
					(v) =>
						`${v.id} (${v.impact}): ${v.nodes.length} × ${v.nodes[0]?.target.join(' ')}`
				);
				expect(summary, summary.join('\n')).toEqual([]);
			});
		}
	});
}
