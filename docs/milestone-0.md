# Milestone 0: baseline running

**Goal: the smallest end-to-end slice.** Open a folder, create a task, run one Claude Code agent in a worktree, and watch the card move **Building → Validating → In Review → Ready**. Everything runs locally on Linux. There is no forge in M0: "In Review" means a local review where you approve the diff.

## Scope

**In scope**
- `agt daemon` running on a local Unix socket, holding a SQLite store.
- Electron with one window, File → Open Folder, and several projects shown as tabs.
- Board with the four columns. Tasks are created from a dialog.
- One attempt per task: a git worktree on branch `agt/<slug>`, running `claude -p` in stream-json mode.
- An attempt detail panel showing the live transcript and a diff.
- Validation: one project-configured command (e.g. `vp check`) run in the worktree.
- Approve, which merges the branch into the base locally (a merge commit, not a squash or rebase), then Ready. Reject, which sends feedback to the agent and moves the card back to Building.
- Permission requests shown as cards. The M0 policy is "allow edits inside the worktree, ask for everything else".

**Not in M0**
- forges and PRs
- SSH remotes
- the orchestrator agent
- packages and monorepo scope
- terminals
- Windows packaging

The ports for these already exist in M0, with only the fake implementations.

## Steps

Each step ends with something you can run. A ✅ marks a step that is merged.

1. ✅ **Repository skeleton.** Cargo and pnpm workspaces, `vite.config.ts`, the lint block, `rust-toolchain.toml`, and CI running T0 and T1 on an empty crate set. It also includes the guardrails from [conventions.md](conventions.md):
   - `CLAUDE.md`, `docs/glossary.md` and `docs/adr/`;
   - `clippy.toml` bans, `deny.toml` dependency rules, and `xtask arch-check`;
   - `packages/ui` with the token reset and Storybook;
   - Oxlint app overrides, and the edit-time lint hook. *Done when:* a CI run on the empty skeleton is green in under 2 minutes.
2. ✅ **`agt-domain` and `agt-protocol`.** IDs, `Task`, `Attempt`, `TaskFacts`, `column()` with a table test, the RPC method and event map, and the ts-rs export into `packages/protocol`. *Done when:* `vp run gen` produces typed TS, and the drift check runs in CI.
3. ✅ **`agt-store`.** Migrations, repositories, `change_log` triggers, and the broadcaster. *Done when:* the T2 test "insert task, then a subscriber gets the event" passes.
4. ✅ **`agt-vcs-git`.** Worktree add, remove and preserve; diff; commit; merge. *Done when:* the T2 tests against temporary repositories pass.
5. ✅ **`agt-provider-claude` plus `FakeProvider`.**
   - The stream-json parser has insta fixtures.
   - The `--permission-prompts host` control channel works, with the daemon answering permission prompts. This is the riskiest unknown, so do it first.
   - The contract suite passes against the fake.
   - *Done when:* one manual run with the real `claude` passes.
6. ✅ **`agt-daemon` and the `agt` binary.** Use cases: `project.open`, `task.create`, `task.start`, `attempt.approve`, `attempt.reject`, `permission.answer`, `board.subscribe`. The validation runner. *Done when:* `agt task create … && agt task start …` drives a fake attempt all the way to Ready from the CLI.
7. ✅ **Electron shell.**
   - Main spawns or discovers the daemon and routes frames over a MessagePort.
   - Preload exposes the `api`.
   - The renderer uses shadcn and has: the File menu, project tabs, the board, the transcript, the diff (CodeMirror merge view), and permission cards.
   - *Done when:* a Playwright `_electron` smoke test passes with the fake provider.
8. ✅ **The real run.** Open this repository in Agenticator itself, create the task "add a CONTRIBUTING.md", watch Claude build it, validation run, the card reach In Review, and approve it into Ready.

## Trying it from the CLI

```sh
agt daemon &                                  # or: agt daemon --provider fake:script.json
agt project open .                            # prints the project, with its id
agt task create --project <id> --title "Add CONTRIBUTING.md" --prompt "Write a short one."
agt task start <task id>                      # prints the attempt
agt task wait <project id> <task id> --column in_review
agt attempt show <attempt id>                 # transcript, pending permission requests, diff
agt attempt approve <attempt id>              # merge commit into the base branch
```

- The daemon keeps its database, socket and worktrees in `--data-dir` (default `$XDG_DATA_HOME/agt` or `~/.local/share/agt`; `AGT_DATA_DIR` overrides it).
- A project's validation command is the `validate` key of `.agt.json` at the repository root.
- `agt permission <request id> --allow` or `--deny "<message>"` answers a request the policy did not settle.
- Agents run on your default Claude model. There is no per-task or per-project model setting yet.

## Trying it in the app

```sh
cargo build -p agt        # the app starts target/debug/agt as its daemon
pnpm exec vp run dev      # Electron with hot reload
```

- The app and the CLI share one daemon: both use the default data directory unless `AGT_DATA_DIR` is set. The app connects to a running daemon, or starts one that keeps running after the window closes. Its output goes to `daemon.log` in the data directory.
- `AGT_BIN` points the app at another `agt` binary. `AGT_PROVIDER=fake:<script.json>` makes the daemon it starts replay a scripted agent.
- File → Open Folder adds a project tab. "New task" creates a task and starts its attempt. Clicking a card shows the transcript, pending permission requests and the diff, with Approve, Reject and Resume.
- The smoke test is `pnpm exec vp run --filter @agt/desktop e2e` (under `xvfb-run` when there is no display). It needs the `agt` binary built first.

## Exit criteria

All four were met on 2026-12-07.

- PR CI takes 5 minutes or less with a warm cache. It takes about 2 minutes.
- The PR tier is T0 to T2 plus the fake-provider Electron smoke test.
- Step 8 works twice in a row: two tasks running in parallel on the same project.
- Killing and restarting the daemon while an attempt runs marks it Interrupted. "Resume" continues the attempt using `--resume`.

The real run used the app with the Claude provider on a clone of this repository, driven by a Playwright script that is not checked in. It ran four tasks to Ready: one alone, two in parallel, and one across a daemon restart. Two things it showed:

- After a daemon restart the transcript starts empty, because transcripts are held in memory. The resumed session's events appear as they arrive.
- A detached daemon inherits open file descriptors from Electron. This only matters under Playwright, whose `app.close()` waits for them.

## After M0

| Milestone | Scope |
|---|---|
| M1 | GitHub forge: push, open the change request, observe CI and reviews, merge-base nudges. In Review and Ready now come from the forge. |
| M2 | SSH remotes on Linux: bootstrap, `agt proxy`, reconnect and replay. Also the Windows detached-process prototype. |
| M3 | Forgejo forge (shares its code with Gitea). Monorepo packages and task scope. |
| M4 | The orchestrator agent: the MCP tool surface, the outbox, the Backlog column, and AI review. |
| M5 | Windows daemon and desktop packaging. Embedded terminals and "open in terminal". |
| M6 | Sandboxes: per-attempt browser leases, dev-server previews, `tcp.forward` ([sandboxes.md](sandboxes.md)). Android and iOS follow. |
| M7 | Mobile: iroh transport and QR pairing (spike first), Expo app, push relay ([mobile-remote.md](mobile-remote.md)). The iroh spike can run in parallel with any earlier milestone. |
