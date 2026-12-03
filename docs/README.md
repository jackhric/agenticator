# Agenticator: research and plan

| # | Deliverable | Doc |
|---|---|---|
| 1 | How Orchestrator.inc works (loop, board, CLI, integrations, what to copy or drop) | [research/orchestrator.md](research/orchestrator.md) |
| 2 | VS Code Remote-SSH and how Agenticator adapts it | [research/remote-ssh.md](research/remote-ssh.md) |
| 3 | Architecture: crates, domain model, provider and forge ports, process model, answers to the open questions | [architecture.md](architecture.md) |
| 4 | Tooling and CI/CD, built for speed | [tooling-ci.md](tooling-ci.md) |
| 5 | Test strategy | [testing.md](testing.md) |
| 6 | Milestone 0: baseline running | [milestone-0.md](milestone-0.md) |
| 7 | Differences from Orchestrator.inc | [differences.md](differences.md) |
| – | Best-practices research (Rust, TS/Vite+, shadcn, Electron) | [research/best-practices.md](research/best-practices.md) |
| – | **Handoff: scaffolding plan for the next session (parallel agents)** | [handoff-scaffold.md](handoff-scaffold.md) |
| – | Conventions: primitives, sources of truth, and how they're enforced | [conventions.md](conventions.md) |
| – | Claude Code stream-json protocol: spike write-up and fixtures | [research/claude-stream-json.md](research/claude-stream-json.md) |
| – | Glossary: the domain vocabulary | [glossary.md](glossary.md) |
| – | Architecture decision records | [adr/README.md](adr/README.md) |
| – | Mobile app and remote access from anywhere (iroh, QR pairing, push) | [mobile-remote.md](mobile-remote.md) |
| – | Per-agent browsers, Android emulators and iOS simulators | [sandboxes.md](sandboxes.md) |

## Key decisions

- **A separate Rust daemon, `agt`, runs on every host.** It speaks JSON-RPC over a Unix socket or named pipe, or over `ssh host agt proxy`. No napi-rs, and no TCP port.
- **Electron stays.** Tauri is not worth switching to: WebKitGTK on Linux is the risk, and Tauri's in-process Rust bridge buys nothing once the core is a separate daemon.
- **One monorepo:** Cargo plus pnpm workspaces, with `vp run` as the single task entry point. ts-rs generates the protocol types for TypeScript.
- **Claude Code runs headless** (`-p` with stream-json). The daemon answers its permission prompts.
- **The board is derived from stored facts**, not stored itself. Validation runs locally before any PR is opened.
- **CI runs on a persistent self-hosted Forgejo Actions runner** with sccache.

## Needs verification before committing

| Item | Where it is checked |
|---|---|
| Windows: whether agents survive after the OpenSSH session that started the daemon ends | M2 prototype |
| forgejo-runner Windows host mode, and whether Forgejo v17 has a merge queue | Before CI setup |
| Vite+ `vp run` cache correctness on Windows | Nightly uncached run |
| iroh connection success on cellular / carrier NAT, battery use, Android Kotlin bindings | Mobile P0 spike |
| Real memory per headless Chromium or emulator; nested KVM on remote boxes | Before M6 |
