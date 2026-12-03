# Glossary

One line per term. Every Rust type, wire type and UI label uses these words; don't invent synonyms. Definitions come from [architecture.md](architecture.md).

| Term | Meaning |
|---|---|
| **Host** | A machine running an `agt` daemon: the local one, or one reached over SSH or iroh. Each host has its own SQLite database. |
| **HostPlatform** | The value describing a host's OS and architecture. The core reads it instead of knowing the OS. |
| **HostPath** | An opaque path on a host. Never a `PathBuf` in domain or protocol code. |
| **Project** | One git repository on one host, opened in Agenticator. It owns a board. |
| **Workspace** | A window's set of open projects plus its layout. UI state, not domain state. |
| **Package** | A unit inside a monorepo (a Cargo crate, a pnpm package, …), found by a `PackageDetector`. |
| **RepoRelPath** | A validated path relative to a project's repository root. |
| **Remote** | A git remote of a project. It resolves to a forge host. |
| **Task** | A piece of work on a project: title, prompt, scope and base branch. The aggregate root of the Work context. |
| **Scope** | What a task covers: the whole repository, or a non-empty set of packages. |
| **Attempt** | One agent run of a task, in its own worktree and branch. A task can have several. |
| **TaskFacts** | The stored facts about a task from which its board column is derived. |
| **Board** | A project's columns of tasks. Derived from stored facts, never stored itself. |
| **Card** | A task as the board shows it: the task, its derived column and its attempts. |
| **Column** | Backlog, Building, Validating, In Review, Ready or Archived. It says whose turn it is. |
| **Validation** | The project's check commands, run locally in the attempt's worktree before a change request is opened. |
| **Provider** | An agent implementation behind the `AgentProvider` port (Claude Code first; a fake for tests). |
| **Capabilities** | The struct listing what a provider or forge supports. Checked as a value, not by probing for traits. |
| **AgentSession** | The provider-neutral record of one agent conversation. It keeps the provider's native session ID for resume. |
| **AgentEvent** | A normalised event from an agent run: message, tool use, tool result, permission request, usage, idle, exited. |
| **Permission request** | An agent asking to do something its policy doesn't allow outright. Answered by policy or by the user. |
| **Orchestrator** | An optional agent session with the Orchestrator role. It plans and directs attempts through MCP tools and cannot edit files. |
| **Worker** | The agent session that carries out an attempt. |
| **Nudge** | A daemon rule that turns a fact (CI failed, merge conflict) into a turn sent to a worker, de-duplicated durably. |
| **Outbox** | The durable queue of worker reports and daemon facts, delivered to the orchestrator in batches. |
| **Worktree** | The git worktree an attempt runs in. |
| **Forge** | A git hosting service behind the `Forge` port: GitHub, Forgejo, Gitea or GitLab. |
| **ForgeHost** | A forge's kind plus base URL, resolved from a remote. |
| **Change request** | The neutral name for a pull request or merge request. |
| **Check** | A CI status or check run reported by a forge on a change request. |
| **Review** | A review on a change request, by a human or an AI. Its discussions are review threads. |
| **Port** | A trait in `agt-core` that the core depends on. |
| **Adapter** | A leaf crate implementing a port. Adapters never depend on each other. |
| **Lease** | A sandbox resource (browser, emulator, simulator) held by one attempt for a time. |
| **Protocol** | The JSON-RPC methods, events and wire types in `agt-protocol`, generated into `@agt/protocol`. |
