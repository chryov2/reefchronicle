// ESLint config for shared packages/*. Apps keep their generator-provided configs
// (apps/web, apps/desktop: sv; apps/mobile: expo lint).
import js from '@eslint/js';
import { defineConfig, globalIgnores } from 'eslint/config';
import ts from 'typescript-eslint';

export default defineConfig(
	globalIgnores(['apps/**', 'services/**', 'infra/**', '**/schema.d.ts']),
	js.configs.recommended,
	ts.configs.recommended
);
