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
    plugins: ['typescript', 'unicorn', 'oxc'],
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
    overrides: [
      {
        files: ['apps/**', 'packages/ui/**'],
        plugins: ['react', 'jsx-a11y'],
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
    },
  },
});
