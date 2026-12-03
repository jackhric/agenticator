# Agenticator

A Rust daemon (`agt`) that runs coding agents in git worktrees, with an Electron UI as one of its clients. Start with [docs/README.md](docs/README.md); the design is in [docs/architecture.md](docs/architecture.md).

## The rule: use the primitives, don't hand-roll them

Every concept has one canonical primitive in one place. Compose it; never re-create it locally. Full detail: [docs/conventions.md](docs/conventions.md).

| What                                 | Home                                                                | Never                                                                          |
| ------------------------------------ | ------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| Domain words                         | [docs/glossary.md](docs/glossary.md)                                | Invent a synonym in a type name or UI label                                    |
| IDs, newtypes, enums, state machines | `crates/agt-domain` (`kernel::newtype!`)                            | Bare `String` IDs, a parallel enum                                             |
| Wire types                           | `crates/agt-protocol` → generated `packages/protocol/src/generated` | Hand-written TS copies, local string unions mirroring a Rust enum              |
| UI components, layout, typography    | `packages/ui` (`@agt/ui`)                                           | Raw `div`/`span`/`button`/`input`/`h1`… or `style={}` in `apps/**`             |
| Design tokens                        | `packages/ui/src/styles/theme.css`                                  | Default Tailwind palette, arbitrary values (`w-[13px]`), per-component `dark:` |
| Decisions                            | `docs/adr/NNNN-title.md`                                            | Adding a crate, port, token category or top-level UI primitive without an ADR  |

Changing a primitive means changing it in its home. A new visual pattern starts in `packages/ui` with a story before any app uses it.

## Rust

- Edition 2024, pinned toolchain, workspace lints (`[lints] workspace = true` in every crate).
- Layering, checked by `cargo xtask arch-check`: `agt-domain` has no `agt-*`, tokio or IO deps; `agt-protocol` and `agt-core` depend on `agt-domain`; adapters depend on `agt-core` and `agt-domain`, never each other; `agt-daemon` wires everything; `agt` is the binary and uses only the daemon, the client and the protocol and domain types.
- Errors: thiserror, one enum per bounded context, each with `kind()`. anyhow only in `crates/agt/src/main.rs`.
- No `unwrap`, `panic!`, `todo!`, `dbg!` outside tests. No `_ =>` arms on our own enums.
- `clippy.toml` bans direct `Command::new`, `SystemTime::now`, `Uuid::new_v4`, `env::var`; use the `agt-core` ports (`ProcessSpawner`, `Clock`, `IdGen`).
- `deny.toml` restricts heavy dependencies to their wrapper crate (`rusqlite` → `agt-store`, …).
- Shared dependency versions live in the root `Cargo.toml` `[workspace.dependencies]`.
- Tests: inline `#[cfg(test)]` for units, one integration binary per crate at `tests/it/main.rs`, hand-written fakes in `agt-testkit` (no mockall). Real SQLite and real git, never the network. See [docs/testing.md](docs/testing.md).

## TypeScript

- pnpm only. Never npm, npx or yarn; use `pnpm dlx` and `pnpm exec`.
- Vite+ (`vp`) is the one toolchain. Lint and format config live only in the root `vite.config.ts`; packages don't define their own.
- Shared versions live in the `catalog:` of `pnpm-workspace.yaml`.
- Every package extends `tsconfig.base.json` and defines `typecheck` (`tsrs --noEmit -p tsconfig.json`) as a task with explicit `cache.input`.
- No TS `enum` (`erasableSyntaxOnly`). Domain enums come from `@agt/protocol`.
- Apps import UI only from `@agt/ui`, not `@radix-ui/*`, `lucide-react` or `clsx`, and never from another package's `src`.

## Commands

Run from the repo root.

| Task                          | Command                                                       |
| ----------------------------- | ------------------------------------------------------------- |
| Install                       | `pnpm install`                                                |
| Format, lint, type-check TS   | `pnpm exec vp check` (`--fix` to apply)                       |
| Whole-program type check      | `pnpm exec vp run -r typecheck`                               |
| TS tests                      | `pnpm exec vp run -r test`                                    |
| Rust format                   | `pnpm exec vp run rust:fmt`                                   |
| Rust lint                     | `pnpm exec vp run rust:clippy`                                |
| Rust tests                    | `pnpm exec vp run rust:test`, `pnpm exec vp run rust:doctest` |
| Dependency and layering rules | `pnpm exec vp run rust:deny`, `pnpm exec vp run rust:arch`    |
| Regenerate protocol types     | `pnpm exec vp run gen` (commit the result; CI fails on drift) |

## Git

- Merge, never rebase. Never force-push. Merge commits only.
- `main` is protected: changes land through a PR with the `ci-ok` check green.
- Never commit secrets or print environment variables in CI logs.

## Comments

Default to zero. Write one only for a fact a competent reader could not recover from the code: a specific bug workaround, an API quirk, a subtle invariant. No banners, no docstrings unless the contract is non-obvious, no narration of edits.
