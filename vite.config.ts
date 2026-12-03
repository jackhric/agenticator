import path from 'node:path';
import { defineConfig } from 'vite-plus';

const rust = (command: string) => ({ command, cache: false });

export default defineConfig({
  fmt: {
    singleQuote: true,
    ignorePatterns: [
      'packages/protocol/src/generated/**',
      'docs/**',
      'spikes/**',
      'pnpm-lock.yaml',
    ],
  },
  lint: {
    plugins: ['typescript', 'unicorn', 'oxc', 'react', 'jsx-a11y'],
    rules: {
      'react/react-in-jsx-scope': 'off',
    },
    categories: {
      correctness: 'error',
      suspicious: 'error',
      perf: 'warn',
    },
    options: {
      typeAware: true,
      typeCheck: true,
    },
    ignorePatterns: ['packages/protocol/src/generated/**', 'spikes/**'],
    jsPlugins: ['./packages/ui/node_modules/eslint-plugin-better-tailwindcss'],
    settings: {
      'better-tailwindcss': {
        cwd: path.join(import.meta.dirname, 'packages/ui'),
        entryPoint: 'src/styles/globals.css',
      },
    },
    overrides: [
      {
        files: ['apps/**', 'packages/ui/**'],
        rules: {
          'better-tailwindcss/no-unknown-classes': 'error',
          'better-tailwindcss/no-restricted-classes': [
            'error',
            {
              restrict: [
                {
                  pattern: '\\[',
                  message: 'Arbitrary values are not allowed; add a token to theme.css.',
                },
              ],
            },
          ],
        },
      },
      {
        files: ['apps/**'],
        rules: {
          'no-restricted-imports': [
            'error',
            {
              patterns: [
                {
                  group: ['@radix-ui/*', 'radix-ui', 'lucide-react', 'clsx'],
                  message: 'Import from @agt/ui (Icon, cn).',
                },
                {
                  group: ['**/packages/*/src/**'],
                  message: "Import the package by name, not another package's src.",
                },
              ],
            },
          ],
          'react/forbid-dom-props': ['error', { forbid: ['style'] }],
          'react/forbid-elements': [
            'error',
            {
              forbid: [
                'div',
                'span',
                'button',
                'input',
                'select',
                'ul',
                'li',
                'h1',
                'h2',
                'h3',
                'h4',
                'h5',
                'h6',
              ].map((element) => ({
                element,
                message: `Use the @agt/ui equivalent instead of <${element}>.`,
              })),
            },
          ],
        },
      },
    ],
  },
  run: {
    tasks: {
      typecheck: {
        command: 'tsrs --noEmit -p tsconfig.json',
        cache: { input: ['vite.config.ts', 'tsconfig*.json'] },
      },
      'rust:fmt': rust('cargo fmt --all --check'),
      'rust:clippy': rust('cargo clippy --workspace --all-targets --profile ci -- -D warnings'),
      'rust:test': rust('cargo nextest run --workspace --cargo-profile ci'),
      'rust:doctest': rust('cargo test --doc --workspace --profile ci'),
      'rust:deny': rust('cargo deny check'),
      'rust:arch': rust('cargo xtask arch-check'),
      gen: rust('cargo xtask gen'),
      dev: { command: 'vp run --filter @agt/desktop dev', cache: false },
    },
  },
});
