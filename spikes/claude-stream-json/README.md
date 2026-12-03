# claude-stream-json spike

Throwaway driver that spawns the real `claude` CLI in stream-json mode, plays the permission-prompt host, and records every line in both directions. Findings: `docs/research/claude-stream-json.md`.

## Re-record

```
export AGT_SPIKE_WORK=/some/scratch/dir
node driver.mjs scenarios/02-allow-then-followup.json fixtures/02-allow-then-followup.ndjson
AGT_SPIKE_SCRUB=<extra,comma,separated,strings> node scrub.mjs fixtures
```

- `AGT_SPIKE_WORK` holds one throwaway git repo per scenario (`repo` key). Scenarios 02 and 05 share `r02`, and 05 must run after 02 (it resumes 02's session). Session ids are fixed, so a second run needs fresh ids or a fresh `~/.claude` (`--session-id` on an existing id fails, see fixture 06).
- The driver drops every env var starting with `CLAUDE`, `ANTHROPIC`, `VSCODE` or `MCP_`, and passes `--setting-sources ""`.
- Fixture lines are `{"t": ms since start, "dir": "stdin"|"stdout"|"stderr"|"meta", "line": "<raw line>"}`.
- `scrub.mjs` rewrites fixtures in place: work dir, home dir, user name, account fields, pid, socket path; it also truncates the `commands`, `slash_commands` and `skills` arrays. Run it before committing, then grep for the user name, `@`, `/home/`, `sk-`.
- `summarize.mjs <fixture>` prints one line per record.
