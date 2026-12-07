# Test strategy: thorough but fast

The rule: **every PR runs only tests that need no network, no real agent and no real forge, and that finish in seconds.** Anything slower runs at merge or nightly, and gets the same coverage there.

## Tiers

| Tier | What | Where | Runs |
|---|---|---|---|
| **T0 static** | clippy (pedantic, `-D warnings`), `vp check` (Oxlint type-aware + tsrs type check) and `tsrs --noEmit` for the whole program, protocol-drift diff, cargo-deny | all | every PR |
| **T1 unit / property** | Pure domain: `column()`, state transitions, newtype parsing, nudge de-duplication, path and platform logic. proptest at 64 cases. insta snapshots for protocol JSON. | inline `#[cfg(test)]`, Vitest (node/jsdom) | every PR, affected only |
| **T2 integration with fakes** | Use cases run end to end in-process: `agt-core` with `FakeProvider` (scripted `AgentEvent` streams), `FakeForge`, `InMemoryStore` (real SQLite `:memory:`), `FakeClock`, and **real git** in temp directories. Also includes the daemon's RPC server tested over an in-memory duplex stream. | `crates/*/tests/it/` | every PR, affected only |
| **T3 adapter contract** | One shared test suite per port. It runs against the fake on every PR, and against the real adapter (Claude CLI, GitHub, Forgejo test instance, SSH container) at the nightly tier. | `agt-testkit::contract::{provider, forge}` | fake on PR, real nightly |
| **T4 E2E** | Playwright `_electron`: open a folder, create a task, `FakeProvider` daemon mode, watch the card move across the board. An SSH-remote E2E against a Docker sshd. | `apps/desktop/e2e` | smoke on PR and on `main`, full nightly |
| **T5 heavy** | llvm-cov, proptest at 1024 cases, mutation testing (cargo-mutants, weekly), uncached full run, packaging dry-run | — | nightly or weekly |

## Rules that keep it fast

- **Real SQLite and real git, but no network.** Both are fast and catch real bugs that mocks hide.
- **A fake agent is a first-class provider.** `agt daemon --provider fake:<script.json>` replays a recorded or scripted Claude session. This one fake drives T2, T4 and UI development. Record fixtures from the real CLI in the nightly contract run, so the fakes stay accurate.
- **Contract tests stop the fakes drifting.** Each `Forge` and `AgentProvider` adapter must pass the same suite as its fake, so a fake cannot silently disagree with reality.
- **Inject time and IDs.** No sleeps in tests. Timers are driven with `tokio::time::pause()`, and settlement windows and debounces are tested in virtual time.
- **One integration binary per crate** cuts link time. nextest runs each test in its own process, in parallel.
- **Frontend:**
  - Logic, stores and the RPC client run on Vitest node/jsdom.
  - Only layout-sensitive components (board drag and drop, resizable panels, virtualised lists) use Vitest browser mode on Chromium, which is the same engine as Electron.
  - Electron E2E stays small and story-shaped.
- **Affected-only on PR, everything nightly.** The uncached nightly run also catches any stale task-cache hit.
- **Windows:** the platform-sensitive crates run on every PR. Everything else runs at the merge gate or nightly.
- **Flaky tests** are retried once in CI (`nextest retries=1`). Any test that needed the retry is reported and must be fixed or quarantined, never ignored.
