import path from 'node:path';
import tailwindcss from '@tailwindcss/vite';
import { storybookTest } from '@storybook/addon-vitest/vitest-plugin';
import react from '@vitejs/plugin-react';
import { playwright } from '@vitest/browser-playwright';
import { defineConfig } from 'vite-plus';

const sources = ['src/**', '.storybook/**', 'package.json', 'tsconfig.json', 'vite.config.ts'];

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { tsconfigPaths: true },
  test: {
    projects: [
      {
        extends: true,
        test: {
          name: 'unit',
          include: ['src/**/*.test.ts'],
        },
      },
      {
        extends: true,
        plugins: [storybookTest({ configDir: path.join(import.meta.dirname, '.storybook') })],
        test: {
          name: 'storybook',
          browser: {
            enabled: true,
            headless: true,
            provider: playwright(),
            instances: [{ browser: 'chromium' }],
          },
        },
      },
    ],
  },
  run: {
    tasks: {
      typecheck: {
        command: 'tsrs --noEmit -p tsconfig.json',
        cache: { input: [...sources, '../../tsconfig.base.json'] },
      },
      test: {
        command: 'vp test run',
        cache: { input: [...sources, '../../tsconfig.base.json'] },
      },
      'storybook:build': {
        command: 'storybook build --quiet -o storybook-static',
        cache: { input: [...sources, '../../tsconfig.base.json'] },
      },
      storybook: {
        command: 'storybook dev -p 6006',
        cache: false,
      },
    },
  },
});
