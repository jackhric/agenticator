# VS Code Remote-SSH, and how Agenticator adapts it

## How Remote-SSH works

Sources: [ssh](https://code.visualstudio.com/docs/remote/ssh), [faq](https://code.visualstudio.com/docs/remote/faq), [troubleshooting](https://code.visualstudio.com/docs/remote/troubleshooting), [tunnels](https://code.visualstudio.com/docs/remote/tunnels). The extension itself is closed source, so the internals here are drawn from the docs and from process listings.

1. **Connect.** VS Code shells out to the user's own OpenSSH `ssh`. It honours `~/.ssh/config`, ProxyJump, the agent and ControlMaster.
2. **Detect the platform** over that session. If detection fails, the user picks one (`remote.SSH.remotePlatform`).
3. **Install the server.** By default the remote downloads it itself. The fallback is a local download followed by a copy over SSH. It installs to `~/.vscode-server/…/<commit>`.
   - **The server is pinned to the client's exact commit.** Several versions can sit side by side, so it is never upgraded in place.
4. **Start the server** with `--host=127.0.0.1 --port=0 --connection-token-file <0600 file> --enable-remote-auto-shutdown`. The server is Node, with child processes for the pty host and the file watcher.
5. **Connect to the server.** The client forwards that localhost port over SSH and speaks a multiplexed WebSocket protocol to it. There is an optional Unix-socket mode, but not for Windows hosts.
6. **Split the work.** The UI, themes and keybindings run locally. Extensions, terminals, the filesystem, file watching, git and language servers run remotely.
7. **Lifetime.**
   - The server survives short disconnects and the client reconnects. It shuts itself down after the last client leaves.
   - There is one server per user per commit. All windows share it.

### Known pain points

These matter for our design:

- **SSH servers with `AllowTcpForwarding no`** break the default mode. This is the most common failure.
- **The Node server needs glibc 2.28 or newer.** Older distros and Alpine are not supported.
- **Windows hosts** need the OpenSSH server, the default shell is `cmd.exe`, and there are no Unix sockets.
- **Clusters with round-robin login nodes** need ControlMaster, otherwise the install connection and the tunnel can land on different nodes.

### The `code` CLI and `code tunnel`

These are written in Rust, in `microsoft/vscode/cli`. Its module layout is the most useful template we have:

- `update_service` and `download_cache` fetch versioned servers into a cache keyed by commit.
- `singleton_server` and `singleton_client` make a second invocation attach to the running instance instead of starting another.
- `service_{linux,macos,windows}.rs` sit behind one `ServiceManager` trait: a systemd user unit, launchd, and a Windows service.
- `json_rpc` and `msgpack_rpc` sit behind one RPC abstraction.

## The Agenticator adaptation

### One binary on every host

`agt` is one static Rust binary. Subcommands:

- `agt daemon`
- `agt proxy`
- `agt mcp`
- `agt hook`
- the user CLI commands

The local machine runs the **same daemon** as a remote host. The desktop app always talks to "a host" through a `HostTransport`, either `Local` or `Ssh`. This makes local and remote the same code path, and agents survive closing the UI.

```
Electron renderer ──WS/JSON-RPC──► Electron main (HostRouter)
                                      ├─ Local: unix socket / named pipe ──► agt daemon (local)
                                      └─ Ssh:   `ssh host agt proxy` (stdio) ──► unix socket / pipe ──► agt daemon (remote)
                                                                                     └─ claude processes, repos, worktrees
```

### Transport: `ssh host agt proxy` over stdio

This deliberately differs from VS Code's port forwarding.

- `agt proxy` is a few dozen lines. It connects to the daemon's per-user socket and pipes bytes between it and stdin/stdout.
- **It needs no port forwarding**, so it avoids VS Code's most common failure. It also works on Windows hosts, where the remote side is a named pipe.
- **SSH does the authentication.** On the remote, the daemon trusts only its `0700` socket or a named pipe whose ACL is restricted to the current user. There is no token to leak.
- **Framing:** length-prefixed JSON-RPC 2.0. Every stream (agent events, terminal bytes, file watch) carries a channel ID, all over one SSH session. MessagePack can be swapped in later behind the codec trait.
- **Reconnect.** Every subscription has a sequence number, and the daemon keeps a bounded replay buffer for each channel. The client resumes from the last sequence number it saw. Laptop sleep loses no agent output.
- **Use the system `ssh` binary, not `russh`**, for v1. We inherit the user's config, keys, hardware tokens and 2FA prompts for free. Revisit `russh` only if we ever need a bundled client.

### Bootstrap: platform-agnostic by design

1. **Probe** with `ssh host 'uname -sm 2>/dev/null || echo WIN'`. If that prints `WIN` or fails, run `powershell -NoProfile -Command "[Environment]::OSVersion; $env:PROCESSOR_ARCHITECTURE"`.
   - Map the result to a target triple. Cache it per host, and let the user override it.
   - The parsed result is a `HostPlatform { os, arch, shell }` value. **Nothing downstream ever string-matches "linux".**
2. **Check what is installed:** `~/.agenticator/bin/<version>/agt`, or `%LOCALAPPDATA%\Agenticator\bin\<version>\agt.exe` on Windows. Each platform has its own `InstallLayout` implementation.
3. **Install if missing.** Try a remote download plus a SHA-256 check first. If that fails, stream the binary over the existing SSH session (`cat > tmp`, or a PowerShell equivalent). Then `chmod` and rename atomically.
   - The desktop app bundles the daemon binaries for every supported target, so **hosts with no internet just work**.
4. **Start or attach.** `agt proxy` spawns the daemon detached if it is not already running. A singleton lock file plus the socket prevents double starts.
5. **Version policy.**
   - The client pins an exact daemon version, and versions sit side by side.
   - The handshake carries a `protocol_version`. A newer client can still attach to an older daemon that has agents running, in read-only or compatible mode, instead of killing them to upgrade.
   - The upgrade happens when the old daemon goes idle.

There are two bootstrap scripts (`sh` and `ps1`) with one contract: print a JSON `{platform, installed_versions}`. All other logic lives in Rust.

### Static Linux builds

Ship `x86_64` and `aarch64` `unknown-linux-musl` builds, with mimalloc as the allocator. **There is no glibc floor**, which removes VS Code's top Linux complaint.

### Daemon lifetime

- **Agents are children of the daemon**, not of the SSH session.
  - Unix: `setsid`, ignore SIGHUP and SIGPIPE.
  - Windows: create the process detached in its own process group, with a job object configured for breakaway.
  - The Windows behaviour is the one real unknown. **Prototype it before M2.**
- **Idle shutdown** happens only when there are zero clients and zero running agents, after a timeout. This is the opposite of VS Code's auto-shutdown, because our work is long-running.
- **An optional `agt service install`** sits behind a `ServiceManager` trait: a systemd `--user` unit plus linger, launchd, or a Windows scheduled task.

### What the remote host needs

- The `claude` CLI, logged in on that host. Agenticator forwards no credentials by default. `ForwardAgent` for git is opt-in.
- `git`.
- The forge CLI or token for that host (`gh`, `fj`, `tea`, or a token in the OS keyring).

The daemon reports each missing piece through `host.doctor`.

### Cross-platform guardrails

These are enforced in code review and by clippy `disallowed_*` rules.

- **Paths:**
  - Remote paths are a `HostPath { platform, raw }` value, never a client-side `PathBuf`.
  - Only the daemon joins and normalises paths.
  - The UI treats them as opaque and asks the daemon for display forms.
- **Shell commands:** the shell is part of `HostPlatform`. Commands are built from argv and run with `Command`, never through a shell string, except in the bootstrap scripts.
- **OS facilities:** service management, signals, sleep inhibit and process-tree kill each sit behind a trait, with one module per OS.
