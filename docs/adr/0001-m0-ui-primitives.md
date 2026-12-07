# 0001: UI primitives for the Milestone 0 screens

- **Status:** Accepted
- **Date:** 2026-12-07

## Context

The Milestone 0 renderer needs a project tab bar, a board, a task dialog, a transcript, a diff and permission cards. Apps may not use raw elements or import Radix, so each of these needs a home in `@agt/ui`. Before this, `@agt/ui` had layout and typography primitives and a button only.

The renderer runs under a Content Security Policy with `style-src 'self'`. CodeMirror and Radix dialogs both inject `<style>` elements at run time, which that policy blocks.

## Decision

Add these top-level primitives to `@agt/ui`, each with a story that runs as a test:

| Primitive | Built on | Purpose |
|---|---|---|
| `AppShell` | – | The window root: a full-height flex column. |
| `Tabs` | Radix Tabs | A tab bar with an actions slot over one content area. |
| `Dialog` | Radix Dialog | A modal with a title and an optional description. |
| `TextField`, `TextArea` | – | A labelled text input and a labelled multi-line input. |
| `Badge` | – | A short status label with a tone. |
| `Board`, `BoardColumn`, `BoardCard` | – | The board. Drag and drop is not part of it yet. |
| `CodeBlock` | – | Preformatted text that wraps and scrolls. |
| `DiffView` | CodeMirror 6 with `@codemirror/merge` | Renders `git diff` output, one read-only merge view per file. |

Existing primitives gained variants instead of new components: `Stack` has `padding`, `Text` has `whitespace`, and `Split` now fills its flex parent.

`DiffView` shows git's hunks. It builds each side of a file from the lines the hunks carry, so it needs no file contents and never diffs whole files. Line numbers are therefore hidden, and each hunk header is shown as a context line.

Inline styles are allowed by nonce, not by `'unsafe-inline'`. The `app://` handler writes a fresh nonce into `index.html` and into the `style-src` directive on every load. The renderer passes it to `setStyleNonce` from `@agt/ui` before rendering, and `DiffView` and Radix read it from there.

## Consequences

- `apps/desktop` renders the whole Milestone 0 flow without a raw element, apart from `<form>`.
- `@agt/ui` now depends on CodeMirror. An app that never shows a diff still bundles it until `DiffView` is split into its own entry point.
- A new library that injects styles must take the nonce from `setStyleNonce`, or its styles are blocked when packaged. The Electron smoke test fails on any blocked style.
- In development the policy uses `'unsafe-inline'` for styles and no nonce, because a nonce in the policy switches `'unsafe-inline'` off and Vite injects styles without one.

## Alternatives considered

- **`'unsafe-inline'` for styles in the packaged app.** Simpler, but it lets injected markup restyle the page. The nonce costs one function call.
- **A re-diff of full file contents in `DiffView`.** It would give real line numbers, but `attempt.get` returns only the patch, and [architecture.md](../architecture.md) asks for git's hunks.
- **A side panel for the task detail, next to the board.** `Split` puts its fixed pane at the start. The task view replaces the board instead, which gives the transcript and the diff the full width and needs no change to `Split`.
