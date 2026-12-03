# Conventions: use the primitives, don't hand-roll them

**The rule.** Every concept has **one** canonical primitive in **one** place. Code everywhere else composes those primitives. It does not re-create them: no ad-hoc `<div>` widgets, no local string unions that mirror a Rust enum, no bare `String` IDs.

**How it holds.** The rule is kept by three layers, cheapest first:
1. **Make the wrong thing impossible.** Visibility, crate boundaries, and design tokens that are the only values available.
2. **Make the wrong thing fail CI.** Lints and dependency bans.
3. **Make the right thing easy to find.** Catalogs, a glossary, ADRs, and agent instructions.

## The central sources of truth

| What | Where | Catalog / how you discover it |
|---|---|---|
| Domain vocabulary (ubiquitous language) | `docs/glossary.md` | One line per term: Project, Package, Task, Attempt, ChangeRequest, Forge, Host, Lease, … Every Rust type and UI label uses these words. |
| Domain primitives (IDs, newtypes, enums, state machines) | `crates/agt-domain` (`kernel` module plus one module per bounded context) | `cargo doc -p agt-domain --open` |
| Wire types (everything the UI or CLI sees) | `crates/agt-protocol` → generated `packages/protocol` | Generated TypeScript types. **Never** written by hand on the TS side. |
| UI primitives (components, layout, typography) | `packages/ui` (shadcn/ui + our compositions) | Storybook (11.x) on `packages/ui`. Every component has a story. Its stories also run as Vitest browser tests. |
| Design tokens (colour, spacing, radius, type scale, motion) | `packages/ui/src/styles/theme.css` (Tailwind v4 `@theme`) | Token page in Storybook. |
| Architecture decisions | `docs/adr/NNNN-title.md` | `docs/README.md` index. |
| Rules for agents (Claude and others) | Root `CLAUDE.md` / `AGENTS.md` → links here | Loaded automatically into every agent session. |

**Changing a primitive.** A change to a primitive means changing it in its home, with an ADR if the change is structural. You never fork it locally.

## Rust

### Primitives live in `agt-domain`

- **One macro for every ID and newtype.**
  - `kernel::newtype!` generates the private field, validating `TryFrom`/`FromStr`, `Display`, serde `try_from`, and ts-rs export.
  - Every ID (`TaskId`, `AttemptId`, …) and every validated string (`BranchName`, `RepoRelPath`, …) is defined with it, so they all behave the same way.
  - The `nutype` crate (0.8) does the same job. Prefer our own small declarative macro, which compiles faster and has no proc-macro dependency.
- **Enums are defined once.**
  - A domain enum lives in its context module.
  - If the UI needs it, `agt-protocol` re-exports or maps it, and ts-rs generates the TypeScript union.
  - Nobody else declares a parallel enum.

### Enforced by the compiler and clippy

- `unreachable_pub` plus `pub(crate)` by default, so internals cannot leak out of their context.
- `clippy::wildcard_enum_match_arm = "deny"` and `match_wildcard_for_single_variants = "deny"`. Adding a variant then forces every `match` to be revisited, instead of being silently swallowed by `_ =>`.
- `clippy.toml`:

```toml
disallowed-methods = [
  { path = "std::process::Command::new", reason = "use agt_core::ProcessSpawner (agt-host)" },
  { path = "tokio::process::Command::new", reason = "use agt_core::ProcessSpawner (agt-host)" },
  { path = "std::time::SystemTime::now", reason = "inject agt_core::Clock" },
  { path = "uuid::Uuid::new_v4", reason = "use agt_core::IdGen" },
  { path = "std::env::var", reason = "read config once in agt-daemon wiring" },
]
disallowed-types = [
  { path = "anyhow::Error", reason = "libraries use per-context thiserror enums" },
]
```

  The `anyhow` ban is scoped to the domain, core and protocol crates via a crate-level `clippy.toml`. The adapters keep the default configuration.

  The `PathBuf` ban is not enabled. The ts-rs derive names `PathBuf` in the code it generates, so the lint fired on every exported type, and a module-wide `expect` would have hidden real uses too. Review covers it: domain and protocol types hold `HostPath` or `RepoRelPath`.

### Enforced by dependency rules

`cargo-deny` checks these in CI:

```toml
# deny.toml — only the named crate may depend on each heavy/IO dependency
[bans]
deny = [
  { name = "rusqlite",     wrappers = ["agt-store"] },
  { name = "reqwest",      wrappers = ["agt-forge-github", "agt-forge-forgejo", "agt-forge-gitlab", "agt-push-relay"] },
  { name = "iroh",         wrappers = ["agt-transport"] },
  { name = "portable-pty", wrappers = ["agt-host"] },
]
```

`windows-sys` and `nix` are not in that list. Third-party crates depend on them too, and `wrappers` would need every such parent named. `xtask arch-check` enforces the same rule for our own crates instead: only `agt-host` may depend on them directly.

### The layering test

The layering test lives in `xtask arch-check` and runs on every PR. It costs about one second. It reads `cargo metadata` and asserts the allowed graph:

```
agt-domain   → (no agt-* deps, no tokio, no IO crates)
agt-protocol → agt-domain
agt-core     → agt-domain
adapters     → agt-core, agt-domain   (never each other)
agt-daemon   → anything
agt          → agt-daemon, agt-client, agt-protocol, agt-domain   (types only; never a store or adapter)
```

## UI

### Primitives live in `packages/ui`

- `packages/ui` holds:
  - shadcn/ui components, added with `pnpm dlx shadcn@latest add`;
  - **layout primitives**: `Stack`, `Inline`, `Grid`, `Panel`, `Toolbar`, `Split`;
  - **typography**: `Heading`, `Text`, `Code`, `Kbd`;
  - **domain-flavoured compositions**: `StatusBadge`, `BoardColumn`, `TaskCard`, `DiffView`, `TerminalView`, `HostIndicator`.
- **Apps compose these and never style raw elements.** `apps/desktop` (and later `apps/mobile`, via a NativeWind twin of the same API) builds screens from them.
- **New visual patterns start in `packages/ui`,** with a story, before any app uses them.

### Enforced by tokens

- In `theme.css`, the default Tailwind palette is reset (`--color-*: initial;`, and the same for spacing and radius if we want to be strict). Only our tokens are defined. So `bg-red-500` simply generates nothing, and the only colours that exist are `bg-surface`, `text-muted`, `border-danger`, and so on.
- Dark mode is a token swap under `.dark`. It is never per-component `dark:` overrides.

### Enforced by lint

Oxlint config (`vite.config.ts` → `lint`), with an override scoped to `apps/**`:

| Rule | Purpose |
|---|---|
| `no-restricted-imports` | Ban `@radix-ui/*`, `lucide-react` and `clsx` imports from apps. They must come from `@agt/ui` (`Icon`, `cn`). Ban relative imports into another package's `src`. |
| Forbid raw layout and interactive elements in `apps/**` (`div`, `span`, `button`, `input`, `select`, `ul`/`li`, `h1`–`h6`) | Use the `@agt/ui` equivalents. Oxlint's `react/forbid-elements` handles this if it's implemented natively. Otherwise a ~30-line local rule loaded through Oxlint `jsPlugins`. ⚠️ JS plugins are **alpha**, so keep this rule tiny and replaceable. |
| `better-tailwindcss/no-unregistered-classes` and a ban on arbitrary values (`w-[13px]`, `text-[#fff]`) | Classes must come from tokens. ⚠️ That plugin (4.11) is not on Oxlint's list of tested JS plugins. Verify it in the skeleton step, and if it doesn't load, fall back to the `@theme` reset above. |
| `className` on `@agt/ui` components only via documented `variant`/`size` props (cva) | Keeps one-off styling out of apps. Enforced in review, plus a lint ban on `style={}` in apps. |
| Ban local string-literal unions that duplicate protocol types | Hard to lint generically. Enforced by the rule "all domain enums come from `@agt/protocol`" in review and in `CLAUDE.md`. `erasableSyntaxOnly` already bans TS `enum`. |

### Enforced by tests

- Storybook stories double as Vitest browser-mode tests (the Storybook Vitest addon), so a component without a story is visible in review.
- An optional visual-regression snapshot per story runs nightly.

## Making it stick for agents

Most code here will be written by agents, so the rules must reach them **before** they write code, not only in CI.

1. **Root `CLAUDE.md` / `AGENTS.md`.** Short and load-bearing. It states the "use primitives" rule, the table of sources of truth above, and links to this file and the glossary. Keep it under about 100 lines so it is actually read.
2. **Project skills** (`.claude/skills/`), with recipes for the common moves:
   - `add-domain-type` (newtype macro, protocol export, regenerate TS);
   - `add-ui-component` (shadcn add, story, tokens only);
   - `add-rpc-method`;
   - `add-forge-capability`.

   A recipe is the cheapest way to make the right path also the easy one.
3. **A PostToolUse hook** runs `oxlint` on an edited TS/TSX file and `cargo clippy -p <crate>` on an edited Rust file. The agent sees a violation immediately and fixes it in the same turn, instead of a red CI run later.
4. **Agenticator dogfoods this.** Its own validation step (Building → Validating) runs `vp check` and `xtask arch-check` in the worktree. So an attempt that hand-rolls a `<div>` button never reaches In Review.

## Reviews

- **PR template checklist.** Did you add a primitive instead of reusing one? Is there a story or a test? Is the glossary updated? Is an ADR needed?
- **ADR trigger.** Anything that adds a crate, a port, a token category, or a top-level UI primitive.
