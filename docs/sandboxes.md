# Per-agent browsers, emulators and simulators (proposal)

**Goal.** Any attempt can optionally lease its own isolated browser, Android emulator or iOS simulator. The agent uses it to run, screenshot and test what it builds. A human can watch the screen and take over from the desktop or the phone.

## What Orchestrator.inc does

**Browsers are owned by Electron, not the daemon.**
- Each session gets a `WebContentsView` in Electron.
- Electron attaches CDP directly, so no remote-debugging port is ever opened.
- Agents drive the browser through `ao browser <agent-browser grammar>`.
- Risky clicks and `eval` require approval in the UI.
- On **remote hosts, every session shares one browser**, with shared tabs and cookies. The agent's instructions literally say "coordinate browser use with other agents". That is the weak spot.

**Devices sit behind the `ports.DeviceProvider` interface.**
- It has `Boot`, `Install`, `Launch`, `Screenshot`, `AgentControl` and `RevokeControl`.
- Under it are two pinned npm tools: `expo-device-hub` for the screen stream and `agent-device` for driving the device.
- It streams H.264, with MJPEG as an option on iOS.
- **The lease and budget service** (`internal/devices/budget.go`) is the best prior art. It is copied below.
- Device support does not run on Windows, there is no Linux KVM story, and the daemon runs no per-session Chrome.

**Previews.** `.ao/launch.json` declares the command, with `${PORT}` filled in by the daemon. A PID registry with process start times handles crash recovery. Untrusted previews are served from separate origins.

## Design: `Sandbox` leases, owned by the daemon

This adds one port to `agt-core` and one adapter crate, `agt-sandbox`, with one module per kind.

```rust
pub trait SandboxProvider: Send + Sync {
    fn kind(&self) -> SandboxKind;                       // Browser | Android | Ios
    async fn probe(&self, host: &HostCtx) -> Capability; // available | unavailable{reason}: no /dev/kvm, no WHPX, no xcrun…
    async fn acquire(&self, spec: SandboxSpec, attempt: AttemptId) -> Result<Lease, SandboxError>;
    async fn release(&self, lease: &LeaseId) -> Result<(), SandboxError>;
}

pub struct Lease {
    id: LeaseId, kind: SandboxKind, attempt: AttemptId,
    ports: PortSet,            // cdp, adb pair, grpc, stream, dev-server block
    env: EnvBlock,             // ANDROID_SERIAL, BROWSER_CDP_URL, PREVIEW_URL, PORT…
    tools: ToolBinding,        // MCP server spec bound to *this* lease only
    stream: StreamDescriptor,  // codec + input schema + quality presets
    proc: ProcIdentity,        // pid + start time, for reaping after restart
}
```

### Lease lifecycle

- **One lease per attempt.** Leases are stored in SQLite. When the daemon starts, it reattaches to or reaps orphaned leases, using the pid plus start time.
- **Ports.** A per-host `PortAllocator` owns port ranges: an ephemeral block for CDP and dev servers, and the even/odd pairs 5554–5682 for adb.
- **Memory budget** (Orchestrator's model):
  - Each kind has a weight: Chromium about 0.4 GB (estimate, to be measured), simulator 2.5 GB, emulator 4.5 GB.
  - The budget is about half of RAM. Optionally there is a core budget too.
  - Idle sandboxes suspend after 15 minutes. That drops to 5 minutes under memory pressure warning and 1 minute under critical pressure.
  - Idle sandboxes are evicted to make room.
  - If there is no room, `NoRoom` is returned. It is a retryable error.
- **Warm pool (optional).** Keep booted snapshots ready: Android "ready" snapshots booted `-read-only`, or cloned golden simulators.

### Capabilities per host OS

Each host probes these when it registers, and the UI greys out what isn't available.

| Host | Browser | Android | iOS |
|---|---|---|---|
| Linux | ✅ headless Chromium | ✅ needs `/dev/kvm`. Many cloud VMs lack nested virtualisation, so we probe for it and explain. Redroid is an alternative. | ❌ |
| Windows | ✅ | ✅ WHPX only (AEHD reaches end of life 2026-12-31) | ❌ |
| macOS | ✅ | ✅ HVF | ✅ `xcrun simctl` |

**iOS needs a macOS host.** The remote-host model handles this. Register a Mac mini as an SSH or iroh host, and tasks that need iOS run their attempts there. In the domain, this is a `Task` requirement (`needs: [Ios]`) that host selection respects.

### Each kind

**Browser.**
- The daemon launches headless Chromium per lease with:
  - `--user-data-dir=<lease>/chrome` (a unique profile, which is required anyway);
  - `--remote-debugging-port=0`, with the port read from `DevToolsActivePort`;
  - CDP bound to 127.0.0.1.
- The agent gets Playwright MCP `--cdp-endpoint` or `chrome-devtools-mcp --browser-url` pointed at **its** browser. The daemon owns the browser's lifecycle, so restarting the MCP server loses nothing.
- Destructive actions (submit, pay, delete, `eval`) can be gated behind approval cards, as Orchestrator does.

**Dev servers.**
- Declared in `agt.toml` per project or package: `command = "vp dev --port ${PORT}"`, plus a readiness URL.
- The daemon allocates a block of ports per lease and exports `PORT` and `PREVIEW_URL`.
- The PID registry uses pid plus start time.

**Android.**
- Launched with `emulator @avd -read-only -no-window -no-audio -no-boot-anim -port N -grpc M -snapshot ready`.
- `-read-only` gives a throwaway overlay, so many attempts can share one AVD. **Verify this.**
- Each lease gets `ANDROID_SERIAL=emulator-N`, so `gradlew installDebug` can't install onto another agent's device. This is a known footgun called out in Orchestrator's docs.
- A dedicated adb server port per lease would give full isolation (`ANDROID_ADB_SERVER_PORT`). **Verify this.**
- The app reaches the host's dev server via `adb reverse`.

**iOS.**
- `simctl clone <golden> <lease>`, then `simctl boot`, and `simctl delete` on release.
- simctl can't tap, so input and the UI tree go through idb, AXe or agent-device. XcodeBuildMCP covers build, run and screenshot, with its ui-automation workflow opt-in.

### Tools reach the agent in a way that doesn't depend on the provider

- **The lease produces a `ToolBinding`.** It is an MCP server spec plus an environment block. Each agent provider adapter renders it into its own config. For Claude that is the generated `--mcp-config`, and other harnesses get their own format. Core logic never changes.
- **Pin every tool to the lease's device.** Use `--cdp-endpoint`, `ANDROID_SERIAL` or a UDID.
- **Proxy what can't be pinned.** When a third-party MCP server can't be pinned to one device, the daemon's own HTTP MCP endpoint (`agt mcp`) proxies a narrow toolset bound to the lease: `screenshot`, `tap`, `type`, `snapshot`, `install`, `launch`.
- **Per-lease bearer tokens.** These let the daemon **revoke control mid-session**, which a stdio MCP server can't support.

### Screen streaming and human takeover

```rust
pub struct StreamDescriptor { codec: Codec /* CdpScreencast | Mjpeg | H264 */, input: InputSchema, presets: [Quality; 3] }
```

**Sources per kind:**
- Browser: CDP `Page.startScreencast`, with frames acknowledged back. It uses a separate CDP session from the agent's own, because Chrome allows one screencast per session. Input goes in through `Input.dispatch*`.
- Android: scrcpy H.264. It works headless, with real devices and with Redroid. The emulator's gRPC stream is the alternative.
- iOS: an H.264 helper on the Mac. The tool still needs choosing: idb or the expo-device-hub approach.

**Transport.** The stream is one more channel on the host connection (SSH proxy or iroh QUIC stream), not a separately exposed port. Desktop and phone use the same channel.

**Broker rules** (copied from Orchestrator's `browserstream` broker):
- Control events stay in order.
- Frames are latest-value only, so old frames are dropped when the viewer falls behind.
- Capture stops when the last viewer leaves.
- Presets are high, balanced and low. For example, Android H.264 uses 12, 3 and 0.8 Mbps.

**Takeover.**
- One viewer at a time holds "control". Taking control **pauses the agent's sandbox tool calls**. Handing control back adds a note to the transcript.
- Mobile needs a native H.264 decoder module. Orchestrator wrote Kotlin and Swift players for this. **Budget real effort.**

### Forwarding previews for remote hosts

A `tcp.forward(lease_port)` RPC channel is multiplexed over whatever transport the host uses, so it works the same for SSH and iroh.
- Desktop maps it to a local port and opens it in a tab.
- The phone uses it through the app's built-in WebView proxy.
- Previews are served from a **separate origin** from the app UI, so untrusted preview JavaScript can never reach the app's API.

## Where this fits in the roadmap

| Milestone | Adds |
|---|---|
| After M2 (SSH remotes) | Browser leases + dev-server previews + `tcp.forward`. Linux first, then Windows. |
| Later | Android (Linux KVM, then Windows WHPX), then iOS once a macOS host is registered. |

Mobile screen viewing arrives with mobile P4.

## Unknowns

**Verify before building:**
- Actual memory per headless Chromium and per emulator on your hardware.
- Nested KVM on the remote boxes you plan to use.
- Emulator `-read-only` concurrency on one AVD.
- Device pinning in mobile-mcp.
- Xcode 27 changes: DeviceHub, idb status, and AXe 1.8+.

**Decision to make:** whether to reuse Orchestrator's pinned npm stack (`expo-device-hub`, `agent-device`) for the first device version, or build directly on scrcpy and simctl. The npm stack is faster to ship but adds a Node dependency to the daemon. The direct build is leaner but more work. **Recommendation:** build directly for Android, where scrcpy is mature. For iOS, decide at that milestone.
