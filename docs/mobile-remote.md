# Mobile app and remote access from anywhere (proposal)

**Goal.** A phone app (iOS and Android) that remote-controls one or more `agt` daemons. It works from anywhere: on cellular, behind carrier NAT. You pair it once with a QR code, and it needs **no SaaS dependency**. Your VPS runs only small relay services that never see plaintext.

## What Orchestrator.inc does, and why we won't copy it

Their ADRs 0001 and 0004 describe three steps:
1. A second HTTP listener on the LAN, protected by an 8-character rotating password, with **no TLS**.
2. Tailscale, if the user already has it.
3. A **Cloudflare quick tunnel** for cellular. The phone tries the endpoints in order: LAN, then Tailscale, then tunnel.

Their own ADR documents the problems:
- **Cloudflare can read everything.** Cloudflare terminates TLS, so prompts, diffs, terminal output and the bearer token all exist as plaintext inside Cloudflare.
- **The live event stream broke.** The tunnel buffers response bodies in roughly 128 KB chunks, so the SSE event stream never arrived. They fell back to polling every 2 s, which costs battery.
- **Pairing breaks on restart.** A quick tunnel's hostname changes whenever the daemon restarts, which strands a paired phone.
- **The QR code is a secret.** The pairing QR now carries the long-lived bearer token itself.

The ADR names the fix they never built: *"encrypting payloads before they leave the device, so whoever forwards them holds ciphertext."* That fix is our design.

## Transport: iroh, not embedded headscale

| Option | Verdict |
|---|---|
| **iroh 1.x** (n0, Rust, Apache-2.0/MIT) | **Chosen.** Peers are dialed by their Ed25519 public key. QUIC + TLS 1.3 with raw public keys, so encryption is end to end. It punches holes through NAT (n0 says about 90% succeed) and falls back to a relay that only sees ciphertext. 1.0 shipped in June 2026 with a stable wire protocol. The relay, `iroh-relay`, is one small binary you can host yourself. |
| Embedded headscale / tsnet | Headscale and tsnet are Go and can't be embedded in a Rust daemon. Tailscale's Rust client, `tailscale-rs`, is a v0.7 preview. On iOS, the official Tailscale app takes the single VPN slot. It means running a second control plane for no gain over iroh. **We still support it passively:** if you already run a tailnet, the daemon's optional WebSocket listener works over it. |
| WebRTC (webrtc-rs/str0m + coturn) | It works, but we would have to build signalling and run TURN ourselves, and maintain two stacks that must interoperate. |
| libp2p DCUtR | Hole punching succeeds only about 70% of the time in the large IPFS study, and there are no mobile bindings. |
| Cloudflare/ngrok tunnel | Same problems Orchestrator documented above. At most an optional extra address in the QR code, and only because our end-to-end layer makes it safe. |

### How it fits the existing design

- **Same protocol, new transport.** Today `agt proxy` carries framed JSON-RPC over SSH stdio. An iroh bidirectional stream on ALPN `agt/rpc/1` carries **the same frames**.
- **The daemon side.** The daemon runs an iroh Router that bridges accepted streams to the same RPC handler its Unix socket uses. Terminals, previews and device screen streams each get their own QUIC stream, so one big diff can't stall an approval behind it.
- **Off by default.** The iroh endpoint is opt-in per host (`agt remote enable`). It has no open listening port: it dials out to the relay, and every peer must authenticate with a paired device key. This keeps the "no unauthenticated listeners" rule from [architecture.md](architecture.md).
- **Self-hosted infrastructure.** You run `iroh-relay` on your VPS. The QR code carries the relay URL and the direct addresses, so pkarr DNS discovery isn't needed. **Verify in the spike:** iroh 1.x running with discovery disabled and only these static hints.

### Desktop: add iroh alongside SSH, don't replace SSH

`HostTransport` becomes `Local | Ssh | Iroh`.
- **SSH stays the zero-setup default.** It reuses your existing SSH keys and config, and needs no relay.
- **iroh covers the gaps:**
  - hosts behind NAT that you can't reach over SSH;
  - Windows boxes without OpenSSH;
  - roaming laptops.
- **One auth model.** The desktop becomes just another paired device, with the `admin` scope.
- **When to reconsider.** Revisit replacing SSH only once iroh has been proven in real use. Until then we accept the cost of supporting two transports.

## Pairing by QR

```
agt://pair?v=1&node=<daemon ed25519 pubkey>&relay=<url>&addr=<direct addrs>&s=<32-byte one-time secret>&exp=<≤5 min>
```

1. The desktop UI, or `agt pair` in a terminal, asks the daemon to mint a single-use secret. It shows the QR code, which is also renderable in the terminal for headless hosts.
2. The phone generates its device key in the Secure Enclave or Android Keystore. It dials `node` on ALPN `agt/pair/1`. iroh proves it reached the daemon whose key is in the QR.
3. The phone sends `HMAC(s, tls_exporter ‖ device_pubkey)`. The HMAC is bound to this exact channel and this key, so it can't be relayed or replayed.
4. The daemon stores `Device { pubkey, name, scopes, push_token?, created, last_seen }` and burns the secret.

A leaked QR code is worthless once it has been used or has expired.

**Fallback when the camera isn't available.** A short typed code, carried by SPAKE2/CPace (the Magic Wormhole approach). It is single-use, has a short expiry and allows a limited number of attempts.

**Afterwards, every connection is authorised by the device's key.** Scopes are per device:

| Scope | Allows |
|---|---|
| `view` | Seeing state only. |
| `approve` | Answering permission prompts. |
| `chat` | Messaging agents. |
| `terminal` | Terminal access. **Off by default.** |
| `admin` | Everything. |

The desktop UI lists your paired devices, shows an audit log for each, and can **revoke a device instantly**, which also drops its live connections. The app can optionally require Face ID or a fingerprint before it shows approvals.

**One daemon or many.** The phone pairs with **each daemon** directly, because each host has its own key. That way the phone doesn't depend on the desktop being awake. The app shows a merged board across all paired hosts.

## Push notifications ("an agent needs approval")

- **Why a relay is needed.** Apple's and Google's push services (APNs and FCM) only accept pushes signed with the app's developer credentials, so a daemon on its own can't wake the phone.
- **The relay.** It is `agt-push-relay`, a tiny service on your VPS. It holds the APNs `.p8` key and the FCM credentials.
- **The flow:**
  1. The daemon sends `POST /wake {device_token, collapse_id}`, authenticated with the daemon's key.
  2. The relay sends a **content-free** alert: "Agenticator: action needed".
  3. The app wakes, dials the daemon over iroh and fetches the details.
  4. Optionally, an iOS notification service extension fills in the real text locally.
- **Privacy.** Apple and Google see only that a push happened. The relay never sees content.
- **Later.** UnifiedPush/ntfy for Android phones without Google services.

## Mobile app framework

| Option | Verdict |
|---|---|
| **Expo / React Native** + local native module | **Chosen.** Orchestrator uses the same stack. It shares TS types, the generated protocol client and TanStack Query logic with desktop, though not the shadcn components themselves. NativeWind keeps the Tailwind vocabulary. Needs a custom dev client, not Expo Go. |
| Capacitor | The fallback if reusing the desktop components matters more than a native feel. Lists and terminals will feel weaker. |
| Tauri 2 mobile | Rust runs in-process, which is attractive. The risk is the plugin story for push notifications, QR scanning and background tasks. |

**One shared Rust client crate.** `agt-client` covers the iroh dialer, pairing, framing and reconnect-with-replay. It is exposed to the app through **UniFFI** Swift and Kotlin bindings, wrapped in a thin Expo module. Electron main uses the same crate, so there is one client implementation for both apps. We skip `uniffi-bindgen-react-native` because it is still marked early-stage.

**What the app does, in this order:**
1. A board covering all paired hosts.
2. Approval cards.
3. Chat with an agent or the orchestrator.
4. A diff viewer.
5. Device and browser screen viewing (see [sandboxes.md](sandboxes.md)).
6. Terminals, last and behind their own scope.

## Phases

| Phase | Scope |
|---|---|
| P0 spike (1–2 wk) | `agt-client` on iroh. The daemon Router bridges to the Unix-socket RPC. Self-hosted relay. **Measure** connection success from a phone on cellular behind carrier NAT, and idle battery draw. Check whether the Kotlin/Android build works without building from source. |
| P1 | Pairing, the device table, scopes, the revocation UI and the audit log. iroh becomes an optional desktop transport. |
| P2 | Expo app with the board, approvals, chat and diffs, foreground only. |
| P3 | Push relay, APNs/FCM, notification service extension. |
| P4 | Screen streams, terminals, UnifiedPush. |

These phases slot in after the forge and SSH milestones (M1/M2). See the roadmap in [milestone-0.md](milestone-0.md).

## Unknowns

- iroh's connection success rate on cellular behind carrier NAT. No published figure; the spike measures it.
- Battery cost on phones. No published figure; the spike measures it.
- Android/Kotlin bindings: the docs conflict about whether a source build is required.
- Whether iroh 1.x runs cleanly with discovery disabled and only static relay hints.
- How reliable iOS silent pushes are. We use visible alert pushes regardless.

Sources:
- https://www.iroh.computer/blog/v1
- https://docs.iroh.computer/deployment/dedicated-infrastructure
- https://docs.iroh.computer/languages/swift
- https://docs.iroh.computer/languages/kotlin
- https://tailscale.com/blog/tailscale-rs-rust-tsnet-library-preview
- https://arxiv.org/pdf/2604.12484
- https://claas.dev/posts/expo-with-rust/
- Orchestrator `docs/adr/0001-lan-listener-for-mobile.md` and `docs/adr/0004-cloudflare-tunnel-for-remote-mobile-access.md`
