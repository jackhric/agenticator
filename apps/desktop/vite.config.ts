import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import electron from 'vite-plugin-electron/simple';
import { defineConfig } from 'vite-plus';

const sources = [
  'src/**',
  'index.html',
  'package.json',
  'tsconfig*.json',
  'vite.config.ts',
  '../../tsconfig.base.json',
];

const projects = ['main', 'preload', 'renderer', 'node'];

export default defineConfig({
  plugins: [
    react(),
    tailwindcss(),
    ...(process.env['VITEST'] === undefined
      ? [
          electron({
            main: { entry: { main: 'src/main/index.ts' } },
            preload: {
              input: { preload: 'src/preload/index.ts' },
              vite: {
                build: {
                  rolldownOptions: {
                    output: { entryFileNames: '[name].cjs', chunkFileNames: '[name].cjs' },
                  },
                },
              },
            },
          }),
        ]
      : []),
  ],
  resolve: { tsconfigPaths: true },
  test: {
    include: ['src/**/*.test.ts'],
    environment: 'node',
  },
  run: {
    tasks: {
      dev: { command: 'vp dev', cache: false },
      build: {
        command: 'vp build',
        cache: { input: sources },
      },
      typecheck: {
        command: projects.map((name) => `tsrs --noEmit -p tsconfig.${name}.json`).join(' && '),
        cache: { input: [...sources, 'e2e/**', 'electron-builder.config.ts'] },
      },
      test: {
        command: 'vp test run',
        cache: { input: sources },
      },
      e2e: {
        command: 'vp build && vp test run --config e2e/vitest.config.ts',
        cache: false,
      },
      package: {
        command: 'vp build && electron-builder --config electron-builder.config.ts --dir',
        cache: false,
      },
    },
  },
});
