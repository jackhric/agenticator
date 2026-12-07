# Agenticator architecture (proposal v0)

## Principles

1. **The daemon is the product, and the UI is a client.** One Rust binary, `agt`, runs on every host, including your own machine. Electron, the CLI and the orchestrator agent are all clients of the same JSON-RPC API.
2. **Store facts and derive everything else.** Board columns and display status come from pure functions over stored facts. This idea is taken from Orchestrator's `kanban.go`.
3. **Enforce rules in code, not in prompts.** The orchestrator's limits come from the tools it is given, not from a system prompt asking it to behave. The daemon pushes branches and opens change requests itself, so no agent has to "remember to claim the PR".
4. **The core never knows what kind of git host it talks to.** GitHub, Forgejo and GitLab are adapters behind one `Forge` port.
5. **The core never knows the OS either.** Hosts are described by a `HostPlatform` value. Paths are opaque `HostPath` values. OS facilities sit behind traits.

## Process model

```
┌──────────── Electron ─────────────┐
│ renderer (React, sandboxed)       │
│   │ MessagePort (per host)        │
│ main: HostRouter, menus, updater  │
└───┬──────────────────────┬────────┘
    │ unix socket / pipe   │ `ssh host agt proxy` (stdio)
┌───▼──────────┐       ┌───▼──────────┐
│ agt daemon   │       │ agt daemon   │  (remote host)
│  SQLite      │       │  SQLite      │
│  ├ claude ×N │       │  ├ claude ×N │  each in its own git worktree
│  └ git/forge │       │  └ git/forge │
└──────────────┘       └──────────────┘
```

**Connection.**
- Electron main does not interpret anything. It pipes frames between each renderer MessagePort and a host connection.
- The daemon **only** listens on a socket restricted to the current user: a Unix socket with mode `0700`, or a named pipe whose ACL allows only that user. It opens no TCP port, so Orchestrator's "unauthenticated loopback" problem cannot happen.
- Electron finds the local daemon through `<data_dir>/daemon.json` (pid, socket path, version), the same idea as Orchestrator's `running.json`. If no daemon is running, Electron spawns `agt daemon` detached.
- Remote hosts are covered in [research/remote-ssh.md](research/remote-ssh.md).
- **Third transport: iroh (opt-in).** `HostTransport` is `Local | Ssh | Iroh`.
  - iroh carries the same JSON-RPC frames as the other two transports, over end-to-end-encrypted QUIC.
  - Peers are dialed by their Ed25519 public key, so it works through NAT, with a fallback relay you host yourself.
  - Only paired device keys are accepted.
  - It serves the mobile app and hosts that SSH can't reach. See [mobile-remote.md](mobile-remote.md).

**Agents.**
- Each agent run is a child process of the daemon, started in headless structured mode (see "Claude Code adapter" below).
- The daemon outlives the UI.
- When the daemon itself restarts or upgrades, running attempts are marked `Interrupted`. They are then resumed with the provider's native resume (`claude --resume <session-id>`).
- That is far simpler than Orchestrator's detached per-session hosts and handoff fences. Claude's sessions persist on disk anyway, so we get continuity without a second kind of host process.

**Change events.**
- SQLite triggers append rows to a `change_log` table.
- One in-process broadcaster turns those rows into JSON-RPC notifications.
- Clients subscribe with a sequence number and resume from it after a reconnect.

## Domain model

DDD with **bounded contexts as modules of one `agt-domain` crate**, not one crate each. One crate compiles faster and shares a small kernel of IDs and time types. The contexts are kept apart with `pub(crate)` visibility and clippy `disallowed_*` rules.

| Context | Aggregates and entities | Notes |
|---|---|---|
| **Hosts** | `Host { id, kind: Local \| Ssh{alias}, platform: HostPlatform }` | One SQLite database per host. The UI lists the connected hosts. |
| **Workspace** | `Project`, `Package`, `Remote` | See the mapping below. |
| **Work** | `Task` (aggregate root), `Attempt`, `TaskFacts` | The board column is derived from these. |
| **Agents** | `AgentSession`, `AgentEvent`, `ProviderId`, `Capabilities` | This is the provider-neutral record of what an agent did. |
| **Vcs** | `Worktree`, `BranchName`, `CommitSha` | Implemented with the git CLI. |
| **Forge** | `ForgeHost`, `RepoRef`, `ChangeRequest`, `Check`, `Review`, `ReviewThread` | "Change request" is the neutral name for a PR or MR. |

### Project, workspace and package mapping

The open question was how a project, a workspace and a monorepo package map onto domain types. Each concept gets its own type:

- **Project** = one git repository on one host, opened in Agenticator. It owns a board.
  - Fields: `{ id, host, root: HostPath, default_branch, remotes: Vec<Remote>, settings }`.
  - Opening a folder that is not a repository root resolves to the enclosing repository. A non-git folder is allowed as a "scratch" project with no forge.
- **Workspace** = the VS Code meaning of the word: a window's set of open projects plus its layout. **This is UI state, not domain state.** It is saved as an `.agt-workspace` JSON file or in Electron's user data.
  - Several projects open at once means several tabs or sidebar entries in one window.
  - Projects can live on different hosts in the same window.
- **Package** = a unit inside a monorepo.
  - Fields: `{ id, project, path: RepoRelPath, name, ecosystem: Cargo | Pnpm | Npm | Go | Uv | …, depends_on: Vec<PackageId> }`.
  - Packages are discovered by `PackageDetector` adapters (`cargo metadata`, `pnpm-workspace.yaml`, `go.work`, …) and refreshed when a file watcher fires.
- **Task** = `{ id, project, title, prompt, scope: Scope, base: BranchName, settings }`.
  - `Scope` is either `Repo` or `Packages(NonEmpty<PackageId>)`.
  - The scope drives four things:
    1. The agent's working directory and the context injected into its prompt.
    2. Which validation commands run, affected-only: the scoped packages plus their dependents, worked out from `depends_on`.
    3. Board filters and swimlanes per package.
    4. The default branch name, e.g. `agt/web/fix-login`.
  - The worktree is still the whole repository. Sparse checkout can be added later.
- **Attempt** = one agent run of a task.
  - Fields: `{ id, task, provider, model, worktree, branch, session: AgentSessionId, state }`.
  - A task can have several attempts: a retry, or a "best of N" comparison (see the differences doc).

### Board derivation

```rust
pub enum Column { Backlog, Building, Validating, InReview, Ready, Archived }
pub fn column(task: &TaskFacts, crs: &[ChangeRequestFacts], now: Timestamp) -> Column
```

The board keeps Orchestrator's "whose turn is it" meaning:

| Column | Meaning |
|---|---|
| **Building** | An agent is producing the change, and no change request is open yet. |
| **Validating** | Agenticator owns the next step: local validation commands, CI, AI review, or an auto-fix loop is running. |
| **In Review** | A human owns the next step. |
| **Ready** | Mergeable or merged. |
| **Backlog** | Optional, our addition. A task drafted but not started, so the orchestrator can plan a batch before any agents spawn. |

**Validation happens before the PR exists.** Agenticator runs the project's validation commands locally, in the worktree, before it opens a change request. The commands are the affected package tasks, for example `vp check` or `cargo nextest -p …`. Remote CI then becomes a second gate instead of the first feedback loop. That is faster and cheaper than waiting for CI.

**Tests.** `column()` is tested with a table-driven suite plus proptest invariants:
- A merged change request is always Ready.
- A running attempt with no change request is never Ready.

## Ports

All ports live in `agt-core`, and every adapter is a leaf crate. The ports use native `async fn` in traits for static dispatch. The registries use an object-safe wrapper where dynamic dispatch is needed.

### Agent provider

```rust
pub trait AgentProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn capabilities(&self) -> Capabilities; // resume, structured_events, permission_callback, mcp, models…
    async fn probe(&self, host: &HostCtx) -> Result<ProviderStatus, ProviderError>; // installed? version? logged in?
    async fn start(&self, spec: SessionSpec) -> Result<Box<dyn AgentRun>, ProviderError>;
    async fn resume(&self, spec: SessionSpec, native: NativeSessionId) -> Result<Box<dyn AgentRun>, ProviderError>;
}

pub trait AgentRun: Send {
    fn events(&mut self) -> BoxStream<'_, AgentEvent>;     // normalised: Message, ToolUse, ToolResult, PermissionRequest, Usage, Idle, Exited
    async fn send(&mut self, input: UserInput) -> Result<(), ProviderError>;
    async fn answer(&mut self, req: PermissionRequestId, decision: Decision) -> Result<(), ProviderError>;
    async fn interrupt(&mut self) -> Result<(), ProviderError>;
}
```

- `SessionSpec` covers the working directory, the system prompt addendum, the model, the permission policy, the MCP servers and the environment. It is the same type for every provider.
- **Optional features are fields in `Capabilities`, not a stack of extra traits.** Orchestrator instead discovers about 15 optional interfaces by type assertion. With a `Capabilities` struct, the core checks one value and the UI greys out what a provider can't do.

### Claude Code adapter

This is `agt-provider-claude`. The launch command is:

```
claude -p --input-format stream-json --output-format stream-json --verbose \
       --permission-prompts host --permission-prompt-tool stdio \
       --strict-mcp-config --mcp-config '{"mcpServers":{}}' \
       --session-id <uuid> --model <m> --append-system-prompt <text>
```

A resumed run passes `--resume <uuid>` instead of `--session-id`. The adapter also drops inherited `CLAUDE*`, `ANTHROPIC*` and `MCP_*` variables, so a daemon started from inside a Claude Code session does not leak that session's settings into its agents.

- **Typed events instead of screen-scraping.** Each stream-json line is parsed with serde into typed events.
- **Permission requests go through the daemon.** With `--permission-prompts host`, Claude sends each permission prompt to whoever is driving it. The daemon plays that role over the stream-json control channel. So a permission request becomes a typed `PermissionRequest` event, shown as a UI card or answered by policy. There is no terminal dialog that could get stuck, and nothing can be accidentally typed into it.
  - **Both flags are needed.** The spike on CLI 2.1.334 showed that `--permission-prompts host` alone auto-denies every prompt and sends no control request. Adding `--permission-prompt-tool stdio` makes Claude send `control_request` / `can_use_tool` messages on stdout, which the daemon answers with a `control_response` on stdin. `--help` no longer lists `--permission-prompt-tool` as its own flag, so treat it as unstable and cover it with the nightly contract test.
  - Claude never times out an unanswered request, so the daemon enforces its own timeout.
  - The message format and recorded fixtures are in [research/claude-stream-json.md](research/claude-stream-json.md).
- **Follow-up messages and nudges** are new stream-json user messages written to stdin. This is a protocol write, not pasting into a terminal.
- **"Open in terminal" (later milestone).** Stop the headless run, run `claude --resume <id>` in a PTY owned by the daemon and shown with xterm.js, then switch back to headless. Only one of the two runs at any time.
- **CLI version check.** At `probe()`, the adapter checks the installed `claude` version against a supported range. A contract test runs against the real CLI nightly.

### Forge (git host)

```rust
pub trait Forge: Send + Sync {
    fn kind(&self) -> ForgeKind;                    // GitHub | Forgejo | Gitea | GitLab
    fn capabilities(&self) -> ForgeCapabilities;    // draft_cr, merge_queue, review_threads, check_runs, merge_styles…
    async fn whoami(&self) -> Result<Identity, ForgeError>;
    async fn open_change_request(&self, req: OpenCr) -> Result<ChangeRequest, ForgeError>;
    async fn observe(&self, refs: &[CrRef], since: Option<Etag>) -> Result<Observation, ForgeError>;
    async fn merge(&self, cr: &CrRef, style: MergeStyle, expected_head: CommitSha) -> Result<(), ForgeError>;
    async fn comment(&self, cr: &CrRef, body: Markdown) -> Result<(), ForgeError>;
    async fn post_review(&self, cr: &CrRef, review: ReviewDraft) -> Result<(), ForgeError>;
}
```

**Identifying the forge.**
- Each remote URL is resolved to a `ForgeHost { kind, base_url }`.
- The kind is not guessed from the hostname alone. A self-hosted Forgejo URL looks like any other host, so the daemon probes `GET /api/v1/version`, which Forgejo and Gitea expose, or reads explicit configuration per host. The result is cached.

**Authentication.** Tokens come from a `CredentialSource` chain:
1. An environment variable.
2. The OS keyring.
3. The CLI's token: `gh auth token`, `glab auth token`, or Forgejo's `fj` / `tea` login.

The adapters call the REST or GraphQL API directly. `gh` is only used to get a token, as Orchestrator does. Calling the API directly is faster than spawning a process for every operation, and it is the same code shape for Forgejo.

**Unsupported features.** Any capability a forge lacks returns `ForgeError::Unsupported`, which the UI shows. Examples: a merge queue on Forgejo, or draft change requests on older Gitea.

**Merging.**
- The default `MergeStyle` is `Merge`. Squash and Rebase are configurable per project.
- When the base branch has moved, the daemon runs `git merge origin/<base>` into the task branch.
- On a conflict, the daemon sends the agent a "resolve the conflict" turn. It never rebases or force-pushes.

**Event-driven observation.**
- The daemon prefers forge webhooks or event streams when available. Forgejo webhooks need a reachable URL, so that is opt-in.
- Otherwise it falls back to ETag-guarded polling, with adaptive intervals: fast while a task is in Validating, slow for idle tasks.

### Other ports

| Port | Purpose |
|---|---|
| `Vcs` | git CLI: worktree add and remove, status, diff, commit, merge, push. Removal preserves uncommitted work to `refs/agt/preserved/<attempt>` before deleting. |
| `Store` | One repository trait per aggregate, implemented with rusqlite. |
| `PackageDetector` | One adapter per ecosystem. |
| `Clock`, `IdGen` | Injected so the domain stays deterministic. |
| `ProcessSpawner`, `Pty` | Wrap `tokio::process` and `portable-pty`. These are the only places allowed to call `Command`, which a clippy `disallowed_methods` rule enforces. |
| `HostOs` | `ServiceManager`, process-tree kill, `InstallLayout`, sleep inhibition. One module per OS. |
| `SandboxProvider` | Leases a browser, Android emulator or iOS simulator to one attempt, bound to its ports, tools and screen stream. The memory budget and per-OS capabilities are covered in [sandboxes.md](sandboxes.md). |
| `PushSender` | Sends content-free wake-ups through the self-hosted push relay to paired phones. |

## How the orchestrator agent talks to the workers

**The orchestrator is an `AgentSession` with role `Orchestrator`.**
- It is launched with `--strict-mcp-config` and an MCP server, `agt mcp`.
- `agt mcp` is a stdio shim that connects to the daemon. It identifies the caller with a per-session token passed in the environment.
- The orchestrator's `--allowedTools` list contains only read-only file tools plus the `mcp__agt__*` tools:

| Tool | Purpose |
|---|---|
| `plan_tasks` | Create Backlog tasks with a scope and dependencies. |
| `start_task` | Spawn an attempt. |
| `message_attempt` | Send a turn to a worker. |
| `get_board` | Read the board, derived exactly as the UI shows it. |
| `get_attempt` | Read an attempt's summary, diff stats and last events. |
| `request_review` | Start an AI review. |
| `escalate_to_human` | Hand a decision to the user. |

**Enforced in code, not in the prompt.**
- The orchestrator **cannot edit files**, because it has no edit tools. Orchestrator.inc only asks its orchestrator not to.
- Workers get a smaller MCP tool set, `report_progress` and `ask_orchestrator`, instead of a CLI that pastes text into a terminal.

**Batching reports.** Worker reports and daemon facts (CI failed, review posted) go into a durable **outbox**. This copies Orchestrator's settlement window: completion reports are batched within a debounce window and delivered as one turn, so the orchestrator is not woken for every worker event.

**Nudges are typed rules, not prompt instructions.**
- Daemon rules turn facts into worker turns. Examples: `on CiFailed(checks) if policy.auto_fix_ci -> message attempt`, `on MergeConflict -> merge base, message attempt`.
- Each nudge has a de-duplication signature that is stored durably, so it is sent once and re-armed only after the condition clears.
- The rules run deterministically even if no orchestrator agent exists. The orchestrator is optional: Agenticator works as a pure task board without one.

**Persistence.** Everything above is rows in the host's SQLite database:
- `tasks`, `attempts`, `agent_events`, `change_requests`, `checks`, `outbox`, `nudges`, `change_log`.
- Large event payloads are stored as compressed blobs.
- Transcripts stay in Claude's own session store. We keep a normalised summary plus the native session ID.

## Repository layout

```
agenticator/
├─ Cargo.toml                 # [workspace], [workspace.dependencies], [workspace.lints]
├─ rust-toolchain.toml
├─ crates/
│  ├─ agt-domain/             # pure: ids, contexts, state machines, column(), no tokio/serde_json/IO
│  ├─ agt-core/               # use cases + port traits; depends on domain
│  ├─ agt-protocol/           # RPC methods/events/errors, framing codec, ts-rs export
│  ├─ agt-store/              # rusqlite, migrations, change_log triggers
│  ├─ agt-vcs-git/
│  ├─ agt-provider-claude/
│  ├─ agt-forge-github/       # then agt-forge-forgejo (Gitea shares it), agt-forge-gitlab
│  ├─ agt-host/               # HostPlatform, ServiceManager, InstallLayout, process tree (cfg(unix)/cfg(windows) modules)
│  ├─ agt-transport/          # local socket/pipe, ssh-stdio, iroh (feature); framing, reconnect + replay
│  ├─ agt-client/             # client side of the protocol; used by Electron main and (via UniFFI) the mobile app
│  ├─ agt-sandbox/            # browser / android / ios lease providers, port allocator, stream broker
│  ├─ agt-push-relay/         # tiny VPS service holding APNs/FCM creds; forwards content-free wake-ups
│  ├─ agt-daemon/             # wiring, RPC server, broadcaster, rules engine
│  ├─ agt/                    # the binary: daemon | proxy | mcp | CLI subcommands
│  └─ agt-testkit/            # fakes: FakeProvider, FakeForge, InMemoryStore, FakeClock, temp git repos
├─ apps/
│  ├─ desktop/                # Electron main + preload + renderer (Vite+)
│  └─ mobile/                 # Expo / React Native (later); native module over agt-client
├─ packages/
│  ├─ protocol/               # generated TS types (committed) + typed RPC client
│  └─ ui/                     # shadcn/ui components, Tailwind theme
├─ pnpm-workspace.yaml
├─ vite.config.ts             # Vite+ root: lint/fmt/test/run tasks
└─ docs/
```

**Keeping Rust and TypeScript in sync.**
- `agt-protocol` is the single source of truth.
- ts-rs generates `packages/protocol/src/generated/*.ts`, and CI fails if regenerating them produces a diff.
- The JSON-RPC method map and the event union are generated as well, so the TS client is fully typed with no hand-written copies.

## Frontend

- **Shell.** Electron (latest stable, 45.6 today), packaged with electron-builder 26:
  - Linux: AppImage and deb, with `electron-updater`.
  - Windows: NSIS, signed with Azure Artifact Signing.
- **Hardening.** `contextIsolation`, `sandbox`, no `nodeIntegration`, CSP, the renderer served from an `app://` protocol, and Electron fuses switched off (RunAsNode, NodeOptions, inspect).
- **Preload** exposes one narrow typed `api`: open-folder dialogs, window and menu actions, and `connectHost(hostId) → MessagePort`. `contextBridge` cannot return a MessagePort, so the preload posts it to the page as a transferable in a window `message` event.
- **Renderer libraries:**

| Concern | Library |
|---|---|
| Routing | TanStack Router, memory history (not added yet; Milestone 0 has two views) |
| Server state | TanStack Query. RPC notifications call `setQueryData` or invalidate queries. |
| UI-only state | Zustand (not added yet; Milestone 0 uses component state) |
| Components | shadcn/ui: Resizable, Command (Ctrl+Shift+P), Sidebar, Tabs |
| Board drag and drop | `@dnd-kit` (stable `core`/`sortable`), behind our own `<Board>` |
| Terminals | `@xterm/xterm` 6 + WebGL. The PTY lives in the daemon. |
| Editor and diffs | CodeMirror 6 + `@codemirror/merge` (git's hunks, not a re-diff) |

- **Layout** is VS Code-like:
  - an activity bar;
  - a sidebar with projects, packages and hosts;
  - an editor area with board, diff, terminal and transcript tabs;
  - a bottom panel;
  - a status bar showing the host, the daemon state and the agent count.
- **File menu:** Open Folder…, Open Remote Folder… (SSH host picker), Open Workspace…, Recent.
- **Electron vs Tauri: Electron.** The heaviest load in this app is many xterm WebGL panes plus large diffs, and Linux is the first platform. Linux is exactly where Tauri's WebKitGTK is weakest. Tauri's main advantage, an in-process Rust bridge, is moot once the core is a daemon. The renderer imports nothing Electron-specific beyond `window.api`, so a Tauri port stays possible later.

## Open questions, answered

| Question | Recommendation |
|---|---|
| napi-rs or a daemon? | **A separate daemon** (`agt daemon`) speaking JSON-RPC over a Unix socket or named pipe. It doubles as the SSH remote server, isolates crashes, and avoids Electron ABI rebuilds. napi stays available later for a pure hot-path helper. |
| Electron or Tauri? | **Electron**, for the reasons in the Frontend section. |
| Repository layout? | **One monorepo.** Cargo workspace plus pnpm workspace. Vite+ `vp run` is the single task entry point, and cargo tasks are invoked through it with caching disabled because cargo has its own cache. Details in [tooling-ci.md](tooling-ci.md). |
| Project, workspace and package types? | See "Project, workspace and package mapping" above. |
| Orchestrator ↔ worker? | The daemon owns the processes. One worktree and branch per attempt. A typed MCP tool surface. A durable outbox and nudge rules. SQLite facts with a derived board. |
| CI provider? | See [tooling-ci.md](tooling-ci.md): a persistent self-hosted runner on Forgejo Actions, with GitHub Actions on Blacksmith or Namespace as the alternative. |
