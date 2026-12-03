# How Orchestrator.inc works

Source: `OrchestratorInc/agent-orchestrator` @ `edb113a` (2026-12-04), Apache-2.0. Formerly "Agent Orchestrator" (AO), npm `@aoagents/ao`, CLI `ao`. Paths below are relative to that repo.

## Shape in one paragraph

A single Go binary is everything. `ao daemon` is a long-running server on `127.0.0.1:3001` with SQLite as the only durable store. Every other `ao` subcommand is a thin HTTP client to that daemon. The Electron app, the Expo mobile app and the CLI are all clients. Agent processes run in **detached per-session host processes** (`ao pty-host`, `ao chat-host`), so a daemon restart or upgrade never kills an agent.

## The core loop

There are two layers of "orchestration". Only the second one is an LLM.

### 1. Deterministic supervision, in the daemon

The pipeline is: observe, store facts, derive, nudge.

```
scm.Observer (30s poll, ETag + batched GraphQL) ─┐
Runtime Reaper (5s liveness probe) ──────────────┼─► lifecycle.Manager ─► facts in SQLite
Agent hooks (`ao hooks claude-code <event>`) ────┘        │
                                                          ▼
                                     pendingNudges ─► sessionguard ─► paste into worker
```

- **CI failure** sends a "fix these checks" nudge (if `AutoInjectCI` is on).
- **Unresolved review threads** are relayed (if `AutoInjectReview` is on). They are re-read just before sending, so resolved threads are dropped.
- **Merge conflict** sends an urgent nudge. It is the only kind allowed to reach a session that is waiting for input.
- **De-duplication.** Nudges are de-duped by `(key, signature)`, stored in the DB so a restart doesn't repeat them. They re-arm when the condition clears, and each kind has a maximum number of attempts.
- **Auto-review.** A sweep runs every 60s. When a worker has been idle for at least 1 min and its PR head has not been reviewed, it spawns a **reviewer session**. The reviewer posts inline comments to the PR, pinned to that head SHA. Review runs have compare-and-set state transitions (`queued→launching→running→…`).

### 2. The "orchestrator model"

- It is an ordinary agent session with `Kind=orchestrator` and a system prompt that says "coordinate, never edit code" (`backend/internal/session_manager/prompt.go`).
- Its only tool is the `ao` CLI, run from its own shell: `ao spawn`, `ao send`, `ao session ls/get/interrupt/kill`, `ao review trigger`.
- There is at most one per project.
- **Spawning.** `ao spawn` is `POST /api/v1/sessions`. The daemon creates a git worktree and branch (`orchestrator/<slug>/root`) and launches the harness with `AO_SESSION_ID`, `AO_PROJECT_ID` and `AO_PORT` in its environment, so the child can call `ao` back.
- **Results flow back** through `ao report <checkpoint|needs_input|stuck|done>`. Reports go to an **outbox** table. A coordinator batches them, holding `done` reports for up to 5 min so N finishing workers become one prompt. It delivers the batch to the orchestrator wrapped in `<ao-report-delivery>` tags.
- **Messages between agents** (`ao send`) are pasted into the target's terminal, behind a guard: lease, re-read state, refuse if the agent is blocked on a permission dialog.

## The board

The board is defined in `backend/pkg/contract/kanban.go`: pure reducers with a large test table. **Columns are derived at read time and never stored.**

| Column | Meaning |
|---|---|
| **Building** | No PR yet and the agent is alive. Also used when a human re-prompts after merge. |
| **Validating** | **AO owns the next step**: its own review pass is running or requested changes, or it is fixing CI or addressing feedback. Draft PRs land here too. |
| **In Review** (`needs_review`) | **A human owns the next step**: external changes requested, approved but blocked, or a review failed with no verdict. |
| **Ready** | Mergeable, or approved by a human and green, or merged/closed. |
| Archive | Terminated. |

So "Validating" doesn't mean "tests are running". The organising question is **whose turn is it**. When there are several PRs, the least-ready live PR decides the column. A PR stacked on another open PR is never Ready.

There is also a second derived value, the *display status*, shown inside each column: Working, Blocked, Fixing CI, Reviewing, Merge conflicts, and so on.

## The CLI and its relation to the desktop app

- **One Go binary, built with Cobra** (`backend/cmd/ao`). It contains:
  - the user commands;
  - hidden subcommands: `daemon`, `hooks`, `pty-host`, `chat-host`, `mcp`.
- **Contract:** the CLI never touches SQLite or adapters in-process. Each command maps to one REST route (`docs/cli/README.md`).
- **Electron main builds and bundles that binary and spawns it.** It finds the daemon through the `~/.ao/running.json` handshake: pid, port, and owner (`app`, `persistent` or `headless`). There is also an auto-restart supervisor.
- **Transport:**
  - REST `/api/v1/*` with an OpenAPI spec generated from Go types.
  - SSE for change events. SQLite triggers write to a `change_log` table, a CDC poller reads it into a broadcaster, and the broadcaster feeds SSE.
  - A WebSocket mux for terminals.
- **npm distribution:** `@aoagents/ao` is a Node shim that `spawnSync`s a per-platform optional dependency binary.
- **Remote and mobile:** an opt-in LAN listener with a bearer password, or a Cloudflare tunnel, against a full daemon installed on the remote box. **There is no SSH transport.**

## Integrations

### Claude Code

- **TUI mode** runs the interactive `claude` inside a PTY. It does not use `-p` or `stream-json`.
  - Launch flags: `--session-id <uuid>` (so resume is deterministic), `--permission-mode`, `--settings '<inline json>'`, `--append-system-prompt-file`.
  - `PreLaunch` writes folder trust into `~/.claude.json` so new worktrees never hit the trust dialog.
  - Hooks are written into `<worktree>/.claude/settings.local.json`. Every event runs `ao hooks claude-code <event>`, which POSTs activity to the daemon.
  - Activity states are `active / idle / waiting_input / blocked / exited`. `PermissionRequest` sets **blocked**, and it stays set until the PostToolUse of that same tool.
  - Part of the state comes from **screen-scraping** the terminal ("is the composer empty?").
- **Chat mode** drives a patched `claude-agent-acp` bridge (Node 22, Claude Agent SDK) over ACP, inside a detached chat host.
- **Adapters.** About 45 harnesses implement `ports.Agent` (`GetLaunchCommand`, `GetAgentHooks`, `GetRestoreCommand`, …), plus a long tail of optional capability interfaces discovered by type assertion.

### Git host

- Direct REST and GraphQL calls with a token. Tokens come from `AO_GITHUB_TOKEN`, then `GITHUB_TOKEN`, then `gh auth token`.
- Agents themselves run `gh pr create`, then must `ao session claim-pr`, because attribution by branch name lags.
- There is a provider-neutral layer: `SCMRepo{Provider,Host,Owner,Name}` and `SCMObservation` DTOs, a per-provider `multi` dispatcher, and `ErrSCMUnsupported`. GitHub and GitLab adapters exist. **There is no Forgejo or Gitea support.**
- GitHub shapes still leak into the domain: the PR URL parser, the merge-queue enum, `StaleChangesRequested`, and GitHub identity that is not scoped by host.

### Git worktrees

- Uses the `git` CLI, deliberately not go-git. Worktrees live under `~/.ao/data/worktrees/<project>/<session>`.
- Removal never force-deletes a dirty worktree. It first preserves the work to `refs/ao/preserved/<id>`.
- There is no built-in dependency install, only per-project `postCreate` and `preRemove` shell steps plus symlinks.

### Accounts and telemetry

- The user's own `claude` login is reused, with multi-account switching.
- PostHog and Sentry telemetry is **on by default**, sending an install ID and the GitHub username.
- It adds a `Co-authored-by: orchestrator-inc[bot]` trailer to commits.

## Worth copying

1. **Store facts, derive everything else.** Columns and display status are pure functions with exhaustive test tables.
2. **The "whose turn is it" board semantics.**
3. **One change stream.** DB triggers feed `change_log`, which feeds one broadcaster and the UI. Nothing publishes events by hand.
4. **Detached agent hosts** with replay buffers and exclusive attach. Agents survive daemon restarts.
5. **Durable nudges.** Signature dedup, re-arm when the condition clears, and an urgency gate.
6. **A guarded write path into agents.** Never type into a blocked permission prompt.
7. **A report outbox** with a settlement window, so the orchestrator is woken per batch, not per event.
8. **Review identity tied to the head SHA**, so force-pushes are safe.
9. **Hook-driven activity state** and pinning `--session-id`.
10. **Provider-neutral SCM DTOs**, plus an explicit "unsupported" error.
11. **Preserve-before-destroy** for worktrees, and the `running.json` daemon handshake.
12. **Circuit breaker on auto-spawn.** 3 identical failures pause automatic spawns for 30 min.

## Worth dropping

- **God files:** `session_manager/manager.go` is about 9k lines.
- **About 45 harness adapters** full of TUI-dialog workarounds tied to specific Claude versions, and **screen-scraping**.
- **Two runtimes** (native PTY and tmux) and **two session modes** (TUI and Chat) with handoff machinery between them.
- **Correctness that depends on the prompt.** The orchestrator "must" claim PRs and "must not" code, and coordination happens by pasting text into terminals.
- **Polling everywhere** (30s, 5s, 60s).
- **An unauthenticated loopback API** protected only by an Origin allowlist.
- **294 migrations**, with renumbering churn.
- **Telemetry and bot attribution on by default.**
- **"Workspace" means multiple repos.** There is no awareness of packages inside a monorepo.
