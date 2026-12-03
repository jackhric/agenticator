import { defineConfig } from 'vite-plus';

export default defineConfig({
  run: {
    tasks: {
      typecheck: {
        command: 'tsrs --noEmit -p tsconfig.json',
        cache: {
          input: ['src/**', 'tsconfig.json', '../../tsconfig.base.json', 'vite.config.ts'],
        },
      },
      test: {
        command: 'vp test run --passWithNoTests',
        cache: {
          input: ['src/**', 'tsconfig.json', 'vite.config.ts'],
        },
      },
    },
  },
});
