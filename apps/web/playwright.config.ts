import { defineConfig } from '@playwright/test';

/** Runs against the dev server; the API (localhost:8080) with seed data must be running. */
export default defineConfig({
	testDir: 'e2e',
	timeout: 30_000,
	use: {
		baseURL: process.env.WEB_BASE_URL ?? 'http://localhost:5173',
		trace: 'retain-on-failure'
	},
	webServer: process.env.WEB_BASE_URL
		? undefined
		: {
				command: 'pnpm dev --port 5173',
				port: 5173,
				reuseExistingServer: true,
				timeout: 60_000
			},
	projects: [{ name: 'chromium', use: { browserName: 'chromium' } }]
});
