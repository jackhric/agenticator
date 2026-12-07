# Tooling and CI/CD, built for speed

The engineering priorities are: CI speed, then dev-loop speed, then runtime speed. Every choice below is ranked by those.

## Toolchain

| Concern | Choice | Why |
|---|---|---|
| Rust | latest stable (1.100.1), pinned in `rust-toolchain.toml`; edition 2024, resolver 3 | Reproducible clippy runs; bump the pin by hand when updating. |
| JS package manager | **pnpm only**: no npm, npx or yarn anywhere (scripts, CI, docs, the Electron build). Use `pnpm dlx` instead of `npx`. Pin the version in the `packageManager` field of the root `package.json`. Commit only `pnpm-lock.yaml`. | Workspaces, a content-addressed store, strict dependency resolution, and caches well. |
| JS toolchain | Vite+ 1.x (`vp`): dev, build, check (Oxlint type-aware + Oxfmt + tsrs type checking), test (Vitest), run | One tool. Oxc and Rolldown are the fastest options available. |
| TypeScript type checking | **tsrs** (the Oxc project's Rust port of the TypeScript 7 checker), both as Oxlint's type-aware backend and as the standalone checker. See "Type checking with tsrs" below. | Oxc's benchmarks show up to 5× faster type-aware linting than tsgolint, with about 70% less memory. It is what Vite+ uses under the hood. |
| Task entry | `vp run <task>` at the repo root | One way into every task, for humans and CI. |
| Rust tests | cargo-nextest | Faster than `cargo test`, can be partitioned, can build once into an archive. |
| Snapshots, properties, fakes | insta, proptest, hand-written fakes in `agt-testkit` | Fakes survive refactors and add no macro compile time, unlike mockall. |
| Dependency hygiene | cargo-deny, cargo-machete | Cheap checks. |
| Release | cargo-zigbuild (static musl daemon builds); electron-builder 26 | One command per artifact. |

### How `vp run` relates to cargo

- `vp run` is the orchestrator. Rust tasks call cargo with `cache: false`, because cargo plus sccache already handle Rust caching correctly. The Vite+ automatic input tracker should not have to watch `target/` and `~/.cargo`.
- The research found a stale cache hit with `vp run` on type checking (`tsc`). So type-check and test tasks declare explicit `input` globs, and the nightly job runs everything uncached to catch false hits.
- **If Vite+ task running proves flaky, the fallback is a 30-line `justfile`. That decision can be undone in an hour.**

### Versions

Start on the latest stable release of everything, and the latest LTS for Node.js. Keep them up to date by hand when it's convenient. No automation or CI enforces this for now.

**Baseline as of 2026-12-03:**

| Tool | Version |
|---|---|
| Rust | 1.100.1 |
| Node | 26.14.0 LTS |
| pnpm | 12.26.0 |
| Vite+ | 1.8.0 (latest is 1.9.0; see the note below) |
| TypeScript | 7.0.2 (editor and language service) |
| tsrs | 7.1.0-beta.tsrs8 standalone (latest is tsrs9); Vite+ 1.8.0 bundles tsrs4 for `vp check` |
| Vite | 8.3.x (bundled by Vite+ 1.8.0) |
| Vitest | 5.1.1 (bundled by Vite+ 1.8.0) |
| Oxlint | 1.94.0 (bundled by Vite+ 1.8.0) |
| Electron | 45.6.1 |
| electron-builder | 26.18.0 |

**Why not Vite+ 1.9.0 and tsrs9 yet.** Both were published on 2026-12-03, and pnpm 12 refuses packages younger than its default `minimumReleaseAge` (24 hours). The scaffold pins the newest versions that pass that policy instead of adding exclusions. Bump both in the catalog in `pnpm-workspace.yaml` once they have aged.

**Vite+ pins its own tsrs.** Each Vite+ release depends on one exact tsrs version (1.8.0 on tsrs4, 1.9.0 on tsrs7). So `vp check` and the standalone `tsrs --noEmit` can run different tsrs builds. If their diagnostics disagree, trust the standalone one.

### Type checking with tsrs

- **Install:** `pnpm add -D tsrs` at the root. Oxlint 1.92 and later picks it up automatically as the type-aware backend.
- **What runs per package:**
  1. `vp check`. The root `vite.config.ts` has `lint.options: { typeAware: true, typeCheck: true }`. It lints and type-checks every file Oxlint lints.
  2. `tsrs --noEmit -p <tsconfig>` as its own `typecheck` task. **This step is needed.** Since tsrs 0.25, `--type-check` only checks the files Oxlint lints, so files Oxlint ignores (generated `packages/protocol`, `*.d.ts`, config files) still need a whole-program check.
- **Cache:** both are `vp run` tasks with explicit `input` globs (`src/**`, `tsconfig*.json`, the protocol package's generated files) because of the stale-cache report on type checking.
- **Status:** ⚠️ tsrs is a **beta**. The current version is `7.1.0-beta.tsrs9`, and it targets TypeScript 7.1 beta semantics.
  - Its "fast mode" is on by default under Oxlint. It can change diagnostics for code that depends on checking order or instantiation limits. Leave it on, and set `TSRS_FAST=0` if a diagnostic looks suspicious.
  - Keep `typescript` (7.0.2) installed for the editor's language service, until we decide whether to use tsrs's LSP in VS Code as well.
  - Optional safety net while tsrs is in beta: a nightly `tsc --noEmit` run. If it disagrees with tsrs, that's a tsrs bug report, not a blocker.

### Enforcing pnpm

- **Block npm installs:** the root `package.json` has `"preinstall": "pnpm dlx only-allow pnpm"`.
- **Strict engines:** `pnpm-workspace.yaml` sets `engineStrict: true`. pnpm 12 reads its settings from that file, so there is no `.npmrc`.
- **CI:** jobs install with `pnpm install --frozen-lockfile`. They cache the pnpm store (`pnpm store path`), not `node_modules`.
- **Packaging:** electron-builder runs through `pnpm exec`. The packaging config sets `npmRebuild: false`, because we ship no native Node modules.
- **Mobile app:** Expo commands run as `pnpm exec expo …`.
- **Pinning pnpm:** the `packageManager` field pins the version. Use `vp env` or pnpm's own version management rather than relying on Corepack, which recent Node releases no longer bundle.

## Rust build settings

Workspace `Cargo.toml` (abbreviated; the full lint block is in [research/best-practices.md](research/best-practices.md)):

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
unreachable_pub = "warn"
[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
panic = "deny"
todo = "deny"
dbg_macro = "deny"
indexing_slicing = "warn"
as_conversions = "warn"
await_holding_lock = "deny"
module_name_repetitions = "allow"
missing_errors_doc = "allow"

[profile.dev]
debug = "line-tables-only"
[profile.dev.package."*"]
opt-level = 1
[profile.dev.build-override]
opt-level = 3
[profile.ci]
inherits = "dev"
debug = 0
incremental = false
[profile.release]
lto = "thin"
strip = "symbols"
[profile.dist]
inherits = "release"
lto = "fat"
codegen-units = 1
```

**`clippy.toml`**
- Allow `unwrap`, `expect`, indexing and printing in tests.
- `disallowed_methods` bans `std::process::Command::new` outside `agt-host`, and `SystemTime::now` outside `Clock`. These rules enforce the architecture's boundaries.

**Typing and errors**
- Newtypes everywhere, built with `#[serde(try_from = "String")]` so values are parsed into valid types once, at the boundary.
- Typestate only for lifecycles that live in memory. Stored state machines are enums with transition methods that return `Result`.
- Errors: thiserror 2, with one enum per bounded context. Each error exposes a `kind()` (Transient, NotFound, Auth, Conflict, Unsupported, Internal), and that maps to a JSON-RPC error code. anyhow is used only in `agt/src/main.rs`.

**Build speed**
- Linking: the default rust-lld on Linux x86_64 is enough. mold or wild are not worth the setup.
- Crate structure: about 12 medium-sized crates. The trait crates (`agt-domain`, `agt-core`, `agt-protocol`) stay thin, so editing an adapter never recompiles the core. Run `cargo build --timings` every month or so.
- Test binaries: one integration-test binary per crate (`tests/it/main.rs`). This avoids N separate link steps.

## Pipeline shape

```
PR (required; target ≤ 5 min wall, warm cache)
 ├─ changes        path filter → {rust, ts, protocol, docs}; Cargo.lock/toolchain/root config ⇒ "all"
 ├─ rust-linux     fmt --check · clippy --profile ci -D warnings · nextest (affected crates) · cargo test --doc · protocol diff
 ├─ ts             vp check (lint+fmt+typecheck) · vp test (unit/jsdom + small browser-mode set), affected packages
 └─ win-thin       cargo check + nextest on agt-host, agt-transport, agt-vcs-git, agt-provider-claude (the platform-sensitive crates)
 └─ e2e            build agt · Electron smoke test with the fake provider (Linux, xvfb)
Main / merge gate
 └─ full Rust + TS on Linux, full Windows nextest, Electron smoke E2E (Linux, xvfb)
Nightly
 └─ uncached full run · Claude CLI contract tests · SSH-remote E2E (container sshd) · Playwright Electron (Linux+Windows)
    · llvm-cov · proptest at 1024 cases · cargo-deny advisories · packaging dry-run
Tag
 └─ release matrix: agt {x86_64,aarch64}-linux-musl, x86_64-windows-msvc; Electron AppImage/deb/NSIS; checksums + signatures
```

**Affected-only runs**
- A small script, `scripts/affected.rs` (cargo-script) or `xtask`, reads `cargo metadata`, takes the changed paths, and computes the changed crates plus their reverse dependencies. It emits `-p` flags for nextest.
- On the TS side, `vp run --filter "...[origin/main]"` selects the affected packages.
- Anything touching `Cargo.lock`, `rust-toolchain.toml`, the workspace `Cargo.toml` or `pnpm-lock.yaml` runs everything.

**Sharing builds between jobs**
- Do not split clippy and tests into separate jobs that build the same dependencies twice. Run one job per platform and run the steps sequentially on a warm target directory.
- If a test job needs fan-out, use `cargo nextest archive` once, then `--partition hash:k/N`.

## Where CI runs: recommendation

The pipeline is written once as Actions YAML. Forgejo Actions is close to GitHub Actions syntax, so the same workflows run on both with small `uses:` URL differences.

### Repository on your Forgejo (recommended): Forgejo Actions with a persistent self-hosted runner

- **Runner hardware.** A Linux runner on a fast box with many cores, NVMe storage and plenty of RAM, run in host mode or with persistent volumes. These persist across jobs:
  - `CARGO_HOME`
  - an sccache local disk cache (`SCCACHE_DIR`, about 50 GB)
  - the pnpm store
  - the Vite+ task cache
  - the Playwright browsers
- **Warm builds.** A warm persistent runner does an incremental-equivalent compile with no tarball restore step. Nothing hosted beats that.
- **sccache with `CARGO_INCREMENTAL=0`.**
  - Its cache hits work across branches.
  - With more than one runner, back it with MinIO or S3 so all runners share hits.
- **Isolation trade-off.** Ephemeral containers are cleaner but cold. Use a persistent runner for trusted branches. Use ephemeral runners only if you accept PRs from forks.
- **Windows runner.** Add a self-hosted Windows runner, a VM is fine, with the same persistent-cache approach.
  - ⚠️ I have **not verified** the current state of forgejo-runner's Windows host-mode support for v17. Check that first.
  - The fallback is running only the `win-thin` and nightly Windows jobs on a GitHub-hosted mirror.
- **Merge gating.** I could not confirm a GitHub-style merge queue in Forgejo v17. Use branch protection with required status checks plus "auto-merge when checks succeed". The "main" stage then runs on `push` to main as a post-merge gate. It is merge-commit based, which matches your merge-over-rebase preference.

### Repository on GitHub: GitHub Actions (chosen: `jackhric/agenticator`, public, personal account)

**What applies to this repo specifically:**
- Start on the standard GitHub-hosted runners, which are free for public repos, Windows included.
- There is no merge queue on a personal-account repo. Use required checks plus auto-merge, and run the full suite after merge on `main`.
- The general GitHub notes below still apply, except the merge-queue line.

- Use Blacksmith or Namespace runners. Their caches sit next to the runners, at roughly 0.6× GitHub's per-minute price, according to vendor-reported numbers.
- Use `Swatinem/rust-cache` there. It caches dependencies only and prunes them. Do not combine it with sccache in the same job.
- Use a merge queue with `on: merge_group`, aggregating into one required `ci-ok` job.
- Windows is the expensive part, so keep it thin on PRs.

## Dev loop

- `vp run dev` does three things:
  1. Starts `cargo watch`-style rebuilds of `agt` (or `bacon`).
  2. Starts Vite HMR for the renderer.
  3. Launches Electron against a dev daemon on its own data directory, `AGT_DATA_DIR=.dev/`.
- Protocol changes: `vp run gen` runs the ts-rs export, then the TS client sees the new types immediately.
- `vp staged` runs pre-commit hooks: `cargo fmt`, `vp fmt`, and lint on staged files only.
