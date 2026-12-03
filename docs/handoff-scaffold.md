# Handoff: scaffold Agenticator (Milestone 0, step 1, plus the Claude spike)

> **Status: done on 2026-12-03.** The scaffold and the spike are merged, `main` is protected, and CI is green. This file is kept as a record. Continue with [milestone-0.md](milestone-0.md) step 2. What turned out differently from this plan is listed in "Outcome" at the end.

Read this first, then [README.md](README.md). Read the linked docs as needed. Do not re-research decisions that are already made.

## Decisions already made

| Topic | Decision | Where it's written |
|---|---|---|
| Daemon | Rust daemon `agt` (one binary: `daemon`, `proxy`, `mcp`, CLI). JSON-RPC over a Unix socket or named pipe, and `ssh host agt proxy`. No napi-rs. No TCP listener. | [architecture.md](architecture.md) |
| Shell | Electron, with renderer and preload hardening | [architecture.md](architecture.md) |
| Tooling | pnpm only (no npm, npx or yarn). Vite+ `vp` for dev, build, check, test and run. tsrs for type checking (`vp check` plus `tsrs --noEmit`). Start on the latest stable versions; nothing enforces that. | [tooling-ci.md](tooling-ci.md) |
| Rust | Edition 2024. Workspace lints. Pinned toolchain. thiserror in libraries and anyhow only in the binary. ts-rs generates the protocol types. rusqlite. nextest. | [research/best-practices.md](research/best-practices.md) |
| Primitives and guardrails | `agt-domain` `newtype!` macro. `clippy.toml` bans. `deny.toml` wrappers. `xtask arch-check`. `packages/ui` plus the token reset and Storybook. Oxlint app overrides. `CLAUDE.md`. Edit-time lint hook. | [conventions.md](conventions.md) |
| Tests | Tiers T0 to T5. A PR runs only static checks, unit tests and integration tests with fakes. | [testing.md](testing.md) |
| Git | Merge, never rebase. | |

## Repository and CI (decided)

- **Repo:** https://github.com/jackhric/agenticator. Public, owned by a personal account, empty, and the default branch will be `main`.
- **CI:** GitHub Actions in `.github/workflows/`, on **standard GitHub-hosted runners**. They are free and unmetered for public repos, Windows included.
  - Keep `runs-on` in one reusable place, so a later switch to Blacksmith or Namespace is a one-line change.
  - Use `Swatinem/rust-cache`, plus the pnpm store cache.
- **No merge queue** (personal-account repos don't get one), so this replaces the "merge gate" stage in tooling-ci.md:
  - On PRs: required status checks (one aggregate `ci-ok` job) plus auto-merge.
  - After merge, on `main`: the full Linux, full Windows and Electron smoke runs.
  - Nightly: the scheduled heavy tier.
- **Public repo:** workflows triggered by fork PRs get no secrets. The real-Claude contract tests (nightly) will need a secret or token later; skip them until one exists. Never print environment variables in logs.

## Answers needed from the user before starting

1. **Name:** confirm `agt` as the binary name and crate prefix, and `@agt/*` as the npm scope. If the packages stay private workspace packages, the scope doesn't need to exist on the npm registry.
2. **Merge settings:** should the repo allow merge commits only, disabling squash and rebase merges, to match "merge, never rebase"? Today all three are enabled. Change it with `gh repo edit --enable-squash-merge=false --enable-rebase-merge=false` only after the user confirms.
3. **Branch protection on `main`:** confirm requiring `ci-ok` plus PRs (no direct pushes) once the first CI run exists.

## Pre-flight (main session, before spawning agents)

1. Run `git init -b main`, add the remote `origin` (`git@github.com:jackhric/agenticator.git`), commit `docs/` and push. Agents in worktrees need a commit to branch from. This also sets the repo's default branch.
2. Check the latest versions (`rustup check`, `pnpm view <pkg> version`) and update the baseline table in `tooling-ci.md`.
3. Write the root `Cargo.toml` (workspace, `[workspace.dependencies]`, `[workspace.lints]`, profiles), `rust-toolchain.toml`, the root `package.json` (`packageManager`, `preinstall` only-allow), `pnpm-workspace.yaml` and the root `CLAUDE.md`. **The main session owns these shared root files, so agents never edit them and never conflict over them.**

## Parallel Sonnet agents

Run each agent with `isolation: "worktree"`. Each agent owns the paths listed for it and touches nothing else. The main session merges the branches with merge commits.

| Agent | Owns | Done when |
|---|---|---|
| **A: Rust skeleton** | `crates/*` (empty `agt-domain` with the `kernel::newtype!` macro and its tests, `agt-protocol` with the ts-rs export into `packages/protocol/src/generated`, the `agt` binary stub), `clippy.toml`, `deny.toml`, `xtask/` (`arch-check`, `affected`) | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run`, `cargo deny check` and `cargo xtask arch-check` all pass. |
| **B: UI foundation** | `packages/ui` (shadcn monorepo init, `theme.css` with `--color-*: initial` plus tokens, layout and typography primitives, Storybook with the Vitest addon), `packages/protocol` package scaffolding (not the generated files) | `vp check`, `tsrs --noEmit` and `vp test` pass. The Storybook build works. **Report** whether `react/forbid-elements` exists in Oxlint and whether `eslint-plugin-better-tailwindcss` loads through `jsPlugins`. |
| **C: Electron shell** | `apps/desktop` (main, preload, renderer via `vite-plugin-electron` under `vp`, the hardening from architecture.md, a File → Open Folder stub, electron-builder 26 config with `npmRebuild: false`) | `vp run dev` opens a window that renders a `@agt/ui` component, and a Playwright `_electron` smoke test passes. Start after B has merged, or stub `@agt/ui`. |
| **D: CI** | `.github/workflows/` (no merge queue; see above), the `vite.config.ts` `run.tasks` entries for CI tasks (coordinate the file with the main session) | PR pipeline per [tooling-ci.md](tooling-ci.md) (changes filter, rust-linux, ts, win-thin) green on the skeleton in under 2 minutes with a warm cache. |
| **E: Claude spike** (throwaway, read-mostly) | `spikes/claude-stream-json/` | Record real fixtures of `claude -p --input-format stream-json --output-format stream-json --verbose --permission-prompts host`: a turn that needs a permission, the control request and response, follow-up user messages, `--resume`. Write up the message format in `docs/research/claude-stream-json.md`. **If `--permission-prompts host` doesn't behave as architecture.md assumes, stop and report.** |

Agents A, B, D and E can start at once. C follows B.

## Rules for every agent

- Follow `~/.claude/CLAUDE.md` comment rules. In short: almost no comments, no banners, no docstrings unless they are needed.
- Use the primitives ([conventions.md](conventions.md)). Don't hand-roll replacements for them.
- Use pnpm only. Use the latest stable versions. Never commit secrets.
- Make no commits on `main`. Work only in the agent's own worktree and branch.
- Report back: what you built, the commands you ran with their results, and anything unverified or deviating from the docs.

## After the scaffold

Continue with [milestone-0.md](milestone-0.md) step 2 (`agt-domain` and `agt-protocol` content).

The Orchestrator reference clone in the old session's scratchpad is temporary. If you need it again, re-clone `https://github.com/OrchestratorInc/agent-orchestrator` into a scratch directory. Read it only.

## Outcome

What was built matches the tables above, with these differences:

- **Remote URL.** `origin` uses HTTPS (`https://github.com/jackhric/agenticator.git`). The machine had no SSH key registered with GitHub.
- **Versions.** Vite+ is 1.8.0 and tsrs is beta.tsrs8, Electron is 45.6.0, and Storybook is 11.0.1. The newer releases were under 24 hours old and pnpm 12 refuses those by default. See "Versions" in [tooling-ci.md](tooling-ci.md).
- **Claude flags.** `--permission-prompts host` needs `--permission-prompt-tool stdio` as well. See [research/claude-stream-json.md](research/claude-stream-json.md).
- **Lint questions.** Oxlint has `react/forbid-elements` natively, and `eslint-plugin-better-tailwindcss` loads through `jsPlugins`. Both are on. React lint rules only fire when `react` is in the root `plugins`, not in an override's.
- **`PathBuf` ban.** The ts-rs derive names `PathBuf`, so each module with exported types in `agt-domain` or `agt-protocol` needs `#[expect(clippy::disallowed_types)]`. Decide in step 2 whether to keep the ban there.
- **`@agt/ui` and TypeScript.** Storybook cannot read TypeScript 7 yet, so `packages/ui` aliases `typescript` to TypeScript 6 for Storybook only. Type checking still uses tsrs.
- **CI.** Workflows are `pr.yml`, `main.yml` and `nightly.yml`, with shared `_rust.yml` and `_ts.yml`. Runner labels come from the repository variables `RUNNER_LINUX` and `RUNNER_WINDOWS`. PR runs restore the Rust cache and only `main` runs save it. The `win-thin` crate list is `WIN_THIN_PACKAGES` in `pr.yml`; swap in the platform-sensitive crates as they appear.
- **Line endings.** `.gitattributes` forces LF, because the generated-bindings drift test failed on Windows with CRLF checkouts.

Not verified: Windows builds of the desktop app, real installers (AppImage, deb, NSIS), the nightly workflow (it has not run yet), and a fresh-clone `pnpm install` with Electron's install script.
