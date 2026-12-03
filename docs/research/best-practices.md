# Best-practices research (December 2026)

Crate and package versions were checked on 2026-12-03 against crates.io, npm and vendor docs. Items marked ⚠️ come from a single source or are unverified.

## Rust

### Workspace lints

Paste this at the workspace root. Each crate opts in with `[lints] workspace = true`.

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
missing_debug_implementations = "warn"
unreachable_pub = "warn"
unused_qualifications = "warn"
let_underscore_drop = "warn"
trivial_casts = "warn"
rust_2018_idioms = { level = "warn", priority = -1 }
future_incompatible = { level = "warn", priority = -1 }

[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "warn"
panic = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
print_stdout = "warn"
print_stderr = "warn"
indexing_slicing = "warn"
as_conversions = "warn"
string_slice = "warn"
mem_forget = "deny"
await_holding_lock = "deny"
large_futures = "warn"
clone_on_ref_ptr = "warn"
str_to_string = "warn"
get_unwrap = "deny"
undocumented_unsafe_blocks = "deny"
cognitive_complexity = "warn"
use_self = "warn"
or_fun_call = "warn"
significant_drop_tightening = "warn"
needless_collect = "warn"
module_name_repetitions = "allow"
missing_errors_doc = "allow"
missing_panics_doc = "allow"
must_use_candidate = "allow"
too_many_lines = "allow"
```

- Cherry-pick individual lints from the `nursery` and `restriction` groups. Never enable those groups whole.
- `clippy::redundant_pub_crate` is left off. It asks for `pub` inside private modules, and rustc's `unreachable_pub` asks for `pub(crate)` on the same items.
- CI runs clippy with `-D warnings`. Local builds keep warnings as warnings.
- Pin the toolchain so a new lint doesn't break CI unprompted.

### Types and errors

- **Edition 2024.** Let-chains are stable.
- **Newtypes with private fields**, built with `#[serde(try_from = "String")]`.
- **Typestate** only for lifecycles that live in memory. Stored state machines use enums.
- **`#[non_exhaustive]`** only at real external boundaries.
- **Errors:**
  - thiserror 2.0.x in library crates, with one error enum per bounded context.
  - anyhow 1.0.x only in the binary.
  - Classify errors with a `kind()` method.

### Crate versions

| Crate | Version |
|---|---|
| tokio | 1.54 (explicit features, not `full`) |
| tokio-util | (CancellationToken, codecs) |
| tracing | |
| rusqlite | 0.43 with `bundled` (a faster build than sqlx 0.9 with its offline macros) |
| ts-rs | 12 (specta v2 is still an RC) |
| jsonrpsee | 0.26: heavy, so we hand-roll JSON-RPC over `LengthDelimitedCodec` |
| portable-pty | for terminals |
| notify | for file watching |
| interprocess, or tokio named pipes | for Windows IPC |

### Build speed

- **Linker.** Since Rust 1.90, the Linux x86_64 default linker is rust-lld, so most of mold's gain is already free. Windows still defaults to link.exe.
- **Cranelift** is still nightly only, so skip it.
- **Cache.** sccache 0.20 on persistent or self-hosted runners, or Swatinem/rust-cache on hosted runners. Never use both in the same job.
- **cargo-hakari** is only worth adding if per-package CI builds start rebuilding shared dependencies.

### Testing

| Tool | Version | Use |
|---|---|---|
| cargo-nextest | 0.9.152 | `archive` and `--partition` |
| insta | 1.49 | `--check` in CI |
| proptest | 1.12 | |
| rstest | 0.29 | |
| cargo-llvm-cov | | nightly only, because it rebuilds everything at roughly twice the cost |

- Prefer hand-written fakes to mockall.

## TypeScript, Vite+, shadcn and Tailwind

### Vite+

1.0 was released 2026-09-28, and 1.9.0 is the latest (checked 2026-12-03). MIT licensed. It ships Vitest 5.1 and Vite 8.4.

- **Commands:** `vp dev / build / check / lint / fmt / test / pack / run / staged`.
- **Task caching.** Caching is automatic, based on which files a task reads. Config-defined tasks are cached, and `package.json` scripts are not unless you opt in.
- **Remote cache** is experimental and self-hosted.
- **Risks:**
  - A reported stale cache hit on `tsc`.
  - Windows cache lock issues (#3681).
  - It is young, so pin the version and declare explicit `input` globs on type-check and test tasks.
- **Electron:** there is no official guide. Use `vite-plugin-electron` under `vp`, with `build.rolldownOptions` (Vite 8).

### TypeScript 7

- The Go-native compiler has been stable since 2026-07-08 and is about 10× faster.
- `baseUrl` is gone, so use `paths` or `package.json#imports`.
- The programmatic API is expected in 7.1, so some TS-API tools still lag.
- **Oxlint type-aware linting** has been stable since 2026-09-11. It now has two backends:
  - tsgolint (Go), which covers about 59 of the 61 typescript-eslint type-aware rules;
  - **tsrs** (Rust port of the TS 7 checker; [repo](https://github.com/oxc-project/tsrs), [blog](https://oxc.rs/blog/2026-11-17-faster-type-aware-linting-with-tsrs)). It covers 60 of 62 rules, runs up to 5× faster than tsgolint, and uses about 70% less memory. Oxlint 1.92 and later uses it automatically when it is installed, and Vite+ uses it under the hood. It is still a beta (`7.1.0-beta.tsrs9`).
  - **We use tsrs.** `vp check` with `typeAware` + `typeCheck` checks the files that get linted. A separate `tsrs --noEmit` checks the whole tsconfig program, because files that aren't linted aren't type-checked.
  - Review its autofixes before accepting them.

### Strict tsconfig

```jsonc
{ "strict": true, "noUncheckedIndexedAccess": true, "exactOptionalPropertyTypes": true,
  "noImplicitOverride": true, "noPropertyAccessFromIndexSignature": true,
  "noFallthroughCasesInSwitch": true, "noImplicitReturns": true,
  "verbatimModuleSyntax": true, "isolatedModules": true, "erasableSyntaxOnly": true,
  "noUncheckedSideEffectImports": true, "moduleResolution": "Bundler" }
```

- Expect `exactOptionalPropertyTypes` to clash with Radix and shadcn props.
- Use separate projects for main, preload, renderer and protocol.

### shadcn/ui

- Scaffold a monorepo with `shadcn init -t vite --monorepo`. Shared components go in `packages/ui`.
- Tailwind v4 is added through `@tailwindcss/vite`, with CSS-variable theming.
- Follow Electron's `nativeTheme` for dark mode.
- `react-resizable-panels` v4 changed its API: size values are pixels unless you pass a percent string, and `direction` became `orientation`.
- There is no official kanban component. Use `@dnd-kit/core` and `sortable`, since the new `@dnd-kit/react` is pre-1.0.

### Terminal, editor and diff

| Concern | Choice |
|---|---|
| Terminal | `@xterm/xterm` 6 with `addon-webgl` (the canvas addon was removed). Keep all `@xterm/*` packages on the same version. |
| Editor and diff | CodeMirror 6 with `@codemirror/merge`. It matched git's hunks on 131 of 133 files, against Monaco's 91 of 133. It is about 150 KB gzipped, against Monaco's 580 KB. |

## Electron

### Version and process layout

- **Version:** 45.6.1 is the latest, checked 2026-12-03 (Chromium 156, Node 24). 46 stable is due around 2027-01-05. Start on the latest; see "Versions" in [tooling-ci.md](../tooling-ci.md).
- **Layout:**
  - `main` handles windows, menus, the daemon supervisor and updates.
  - `preload` is sandboxed and bundled as CJS, and exposes one typed `contextBridge` API.
  - The `renderer` is sandboxed.

### Security

- Turn on `contextIsolation` and `sandbox`, and turn off `nodeIntegration`.
- Set a CSP, and serve the renderer from `app://`.
- Block `will-navigate` and `window.open`.
- Validate `senderFrame` and the payload on every IPC call.
- Electron fuses:
  - Turn off RunAsNode, NodeOptions and NodeCliInspect. Re-enable inspect for E2E builds if Playwright needs it.
  - Turn on OnlyLoadAppFromAsar and asar integrity checking.

### Running the daemon

- Use `child_process.spawn` for the Rust daemon. `utilityProcess` is only for Node work.
- Clean up child processes with a Windows job object or `PR_SET_PDEATHSIG` on Linux. Our daemon is meant to outlive the UI, so it is spawned detached on purpose.

### Packaging and signing

- **electron-builder 26** rather than Forge, because Forge's built-in updater only covers Windows and macOS, so it can't auto-update the Linux AppImage. electron-builder supports AppImage, deb and NSIS updates.
- Avoid electron-builder 27, which is still in alpha.
- **Windows signing:** Azure Artifact Signing (generally available since January 2026, about $10 a month). ⚠️ It is available in some regions only.

## Sources

- https://code.visualstudio.com/docs/remote/ssh
- https://viteplus.dev
- https://voidzero.dev/posts/announcing-vite-plus-1-0
- https://oxc.rs/blog/2026-07-22-type-aware-linting-stable
- https://ui.shadcn.com/docs/monorepo
- https://github.com/xtermjs/xterm.js/releases/tag/6.0.0
- https://github.com/l2beat/l2beat/pull/13403
- https://releases.electronjs.org/
- https://www.electron.build/docs/features/code-signing/code-signing-win/
- https://napi.rs/blog/announce-v3
- https://forgejo.org/docs/v15.0/user/actions/advanced-features/
- https://code.forgejo.org/actions/cache
- https://corrode.dev/blog/tips-for-faster-rust-compile-times/
- https://github.com/specta-rs/specta/releases
- https://docs.rs/crate/sqlx/latest/source/CHANGELOG.md
- https://github.com/microsoft/vscode/tree/main/cli/src
