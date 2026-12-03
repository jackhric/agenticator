# Claude Code stream-json host protocol (spike)

CLI under test: `claude` 2.1.334, models `--model haiku` (resolved to `claude-haiku-5-5`). Recorded 2026-12-03. Fixtures are in `spikes/claude-stream-json/fixtures/` (NDJSON, one record per wire line: `{t, dir, line}`; line numbers below are 1-based record numbers in the file). Driver, scenarios and re-record steps: `spikes/claude-stream-json/README.md`.

## Verdict

**Partly.** The mechanism architecture.md assumes exists and works: Claude sends each permission prompt to the driving process as a `control_request` on stdout, and the host answers with a `control_response` on stdin. But the launch command in architecture.md is not enough.

- `--permission-prompts host` alone does not deliver prompts. With only that flag, a tool that needs permission is denied automatically and Claude emits `system/permission_denied`; no `control_request` is ever sent (fixture `01`, line 8, also with an `initialize` request sent first).
- Adding `--permission-prompt-tool stdio` makes prompts arrive (fixtures `02` to `11`). The flag is not listed in `claude --help` as its own option, but the `--permission-prompts` help text names it ("`host` (the SDK host or --permission-prompt-tool)"), and the CLI accepts it. The value `stdio` is what the Agent SDK uses; I did not find it documented in this CLI's help, so it is known from prior knowledge and confirmed by behaviour only.

Working command:

```
claude -p --input-format stream-json --output-format stream-json --verbose \
       --permission-prompts host --permission-prompt-tool stdio \
       --session-id <uuid> --model <m>
```

architecture.md's "`--permission-prompt-tool` is no longer listed as a flag of its own" is true of `--help`, but the flag is still required in practice. That doc line and the launch command need correcting.

## Environment of the recordings

- Child env: every inherited variable whose name starts with `CLAUDE` (this session set `CLAUDECODE`, `CLAUDE_CODE_*`, `CLAUDE_AGENT_SDK_VERSION`, `CLAUDE_EFFORT`, `CLAUDE_PID`), `ANTHROPIC`, `VSCODE` or `MCP_` (`MCP_CONNECTION_NONBLOCKING`) was dropped. Everything else, including `HOME` and so the credentials in `~/.claude`, was kept. Auth was the stored login (`apiKeySource: "none"` in init).
- `--setting-sources ""` was passed. It stops user, project and local settings files from applying (no allow rules matched; `permissionMode` was `default`). It did not remove user-level MCP connectors or custom slash commands from init/initialize output in every case: fixture `07` line 16 shows two claude.ai MCP connectors that appeared in the second turn's init. Use `--strict-mcp-config` with `--mcp-config` in the adapter (not tested here).
- The recordings write session files under `~/.claude/projects/` for the temp working directories; that is normal Claude behaviour and cannot be turned off without `--no-session-persistence` (not used, since resume needed it).

## Wire format

All messages are single-line JSON objects, one per line, both directions. Field order seen on stdout is not stable (the `result` message puts `type` near the end); parse by key.

### Host to Claude (stdin)

| Message | Shape | Fixture |
|---|---|---|
| user turn | `{"type":"user","message":{"role":"user","content":[{"type":"text","text":"..."}]}}` | `02` line 4, 15 |
| initialize (optional) | `{"type":"control_request","request_id":"req_init_1","request":{"subtype":"initialize"}}` | `02` line 2 |
| permission answer, allow | `{"type":"control_response","response":{"subtype":"success","request_id":"<id of the can_use_tool request>","response":{"behavior":"allow","updatedInput":{...tool input...}}}}` | `02` line 10 |
| permission answer, deny | same envelope with `"response":{"behavior":"deny","message":"<text shown to the model>"}` | `03` line 9 |
| permission answer, deny and abort | deny plus `"interrupt":true` | `10` line 9 |
| interrupt | `{"type":"control_request","request_id":"req_interrupt_1","request":{"subtype":"interrupt"}}` | `07` line 10 |

Notes:
- The user message has no `session_id` field; none was needed. A plain string `content` was not tried.
- `updatedInput` was sent as an echo of the request's `input`. Whether it can be omitted, or edited to change what the tool does, was not tested.
- `initialize` is not required: fixture `04` runs the whole permission exchange without it. When sent, the response carries `commands`, `agents`, `models`, `account`, `claude_code_version`, `current_permission_mode`, `session_state`, `capabilities`, `pending_permission_requests`, `pending_user_dialog_requests` (`02` line 3). The `initialize` request also accepts more fields in the Agent SDK (hooks, system prompt, agents); I sent none.

### Claude to host (stdout)

| `type` / `subtype` | Purpose | Fixture |
|---|---|---|
| `control_response` (`success`) | Reply to a host `control_request` (`initialize`, `interrupt`). Interrupt reply body: `{"still_queued":[]}` | `02` line 3, `07` line 11 |
| `system` / `init` | Emitted once per turn, after the user message arrives (not at process start). Has `session_id`, `cwd`, `model`, `permissionMode`, `tools`, `mcp_servers`, `slash_commands`, `skills`, `agents`, `plugins`, `claude_code_version`, `apiKeySource`, `capabilities` | `02` line 5 and 16 |
| `user` (echo, only with `--replay-user-messages`) | Host's user message re-emitted, with `uuid`, `timestamp`, `isReplay:true` | `02` line 6, 17 |
| `assistant` | One content block per message: `text`, `tool_use` (`id`, `name`, `input`, `caller`) or `thinking` (text empty, `signature` set). Same `message.id` repeats across blocks of one API response. Carries per-message `usage` | `02` line 7, 13 |
| `user` (tool result) | `message.content[0]` is a `tool_result` with `tool_use_id`, `content`, `is_error`. Extra top-level `tool_use_result` (tool-specific structured output) and `tool_result_meta[].permission_decision` (`{decision:"accept",source:"user_temporary"}` after a host allow) | `02` line 12 |
| `control_request` / `can_use_tool` | Permission prompt (see below) | `02` line 9 |
| `control_response` (echo) | With `--replay-user-messages`, the host's own `can_use_tool` answer is echoed back on stdout. Without the flag it does not appear (`03` has none) | `02` line 11 |
| `rate_limit_event` | `rate_limit_info` with status, window utilisation. Informational | `02` line 8 |
| `system` / `thinking_tokens` | `estimated_tokens`, `estimated_tokens_delta`, while the model thinks. Informational | `03` lines 11, 12 |
| `system` / `permission_denied` | Only when nobody can answer (`--permission-prompts host` without `--permission-prompt-tool`): `tool_name`, `tool_use_id`, `message` | `01` line 8 |
| `result` | End of turn. See below | `02` line 14, 21 |

Unknown `type`/`subtype` values should be ignored, not fatal: `rate_limit_event` and `thinking_tokens` are examples that an older parser would not know. `--include-partial-messages` (token deltas) and `--include-hook-events` were not used.

### The permission exchange

Request (`02` line 9; a Bash example with richer suggestions is `09` line 7):

```json
{"type":"control_request","request_id":"cabb03c5-d854-4ca5-b8f6-9409afa4f7ad",
 "request":{"subtype":"can_use_tool","tool_name":"Write","display_name":"Write",
  "input":{"file_path":"<WORK>/r02/hello.txt","content":"hi\n"},
  "description":"hello.txt",
  "permission_suggestions":[{"type":"setMode","mode":"acceptEdits","destination":"session"}],
  "tool_use_id":"toolu_018D6CVAwNUHGJFKAvR44VLi"}}
```

- `request_id` is a Claude-generated UUID. The host's `control_response` must echo it in `response.request_id`. Correlation to the preceding `assistant` `tool_use` block is by `request.tool_use_id`.
- `permission_suggestions` for Bash (`09` line 7) include `addRules` (`{toolName, ruleContent}`, `behavior:"allow"`, `destination:"localSettings"`), `addDirectories` and `setMode`. Also `blocked_path` on that request. I did not send any of these back, so what echoing a suggestion as `updatedPermissions` does is untested.
- Timing: the `control_request` is written right after the `assistant` tool_use message (about 15 ms after in `02`). The response was sent immediately by the driver.

Allow (`02` lines 10 to 12): host sends the allow envelope; Claude runs the tool and emits the `tool_result` user message and continues the turn.

Deny (`03` lines 9 to 15): host sends `behavior:"deny"` with `message`. Claude emits a `tool_result` with `is_error:true` whose content is the deny `message` verbatim, then keeps going: the model produced a follow-up text explaining it could not write the file and the turn ended normally with `result` `success`, exit code 0. The model did not retry the tool in this run (it did retry in `08`, below).

Deny with `interrupt:true` (`10`): the tool result is Claude's stock text "The user doesn't want to proceed with this tool use..." (the deny `message` is not used), a second user message `[Request interrupted by user for tool use]` follows, and the turn ends with `result` `error_during_execution` (`is_error:true`, `terminal_reason:"aborted_tools"`). The process exited with code 1 after stdin closed (`10` line 14), unlike the normal paths (0).

Unanswered request (`11`): the driver sent nothing and left stdin open for 240 s. No timeout, re-prompt or error appeared from Claude in that time; the process had to be killed. The host must therefore own any timeout policy.

Stdin closed while a request is pending (`08` lines 8 to 20): Claude fails that tool call with a `tool_result` `is_error:true`, content `Tool permission request failed: AbortError: Tool permission stream closed before response received`. It then continued the turn (the model retried the Write, which failed the same way, then gave a final answer), emitted `result` `success`, and exited 0. So closing stdin does not terminate a running turn.

### Turn end, follow-ups, usage

- A turn ends with a `result` message. Seen: `subtype:"success"` (`is_error:false`, `stop_reason:"end_turn"`, `terminal_reason:"completed"`) and `subtype:"error_during_execution"` (`is_error:true`, after an interrupt or `interrupt:true` deny). Fields of interest: `session_id`, `result` (final text), `num_turns`, `duration_ms`, `duration_api_ms`, `total_cost_usd`, `usage` (token counts incl. cache), `modelUsage` (per model, with `contextWindow`), `model_usage_since_last_result`, `permission_denials`, `uuid`. `total_cost_usd` and `usage` are cumulative for the process; `model_usage_since_last_result` is per turn (`02` line 21 vs line 14).
- Follow-up in the same process (`02`): the host writes a second `user` message after the first `result` (line 15). Claude re-emits `system/init` (line 16) and runs the turn; same `session_id`, context kept (it read back `hello.txt` from the earlier turn). A second `result` ends it. The process stays up between turns as long as stdin is open.
- Writing a user message while a turn is running was not tested (the result has a `queued_turn_count` field, so queueing probably exists; inferred).
- Closing stdin after the last `result` makes the process exit 0 within ~20 ms (`02` lines 22, 23).
- Interrupt (`07`): while a Bash `sleep 20` was running, `control_request/interrupt` got a `success` response, the tool result became "user doesn't want to proceed", then `[Request interrupted by user for tool use]`, then `result` `error_during_execution`. The process stayed alive and accepted the next user message (line 15), whose turn succeeded. The `sleep` did not complete (no `done.txt`).
- Process errors: reusing a session id that already exists with `--session-id` prints `Error: Session ID <id> is already in use.` on stderr and exits 1 with no stdout (`06`). stderr was otherwise empty in every run.

### `--resume`

Fixture `05`: a new process with `--resume <id of 02>` in the same working directory. The `system/init` reports the same `session_id` as the original (no `--fork-session`). Nothing from the old transcript is replayed on stdout. The model answered from the earlier context ("We created `hello.txt`..."). A resumed run needs the same cwd (sessions are stored per project directory; the resume ran in the same directory, a different cwd was not tried). `--session-id` and `--resume` together, and `--fork-session`, were not tried.

## Differences from architecture.md

1. The launch command needs `--permission-prompt-tool stdio` in addition to `--permission-prompts host` (see Verdict).
2. "The control-message format is the one the Agent SDK uses": confirmed for `can_use_tool` requests, allow/deny responses, `initialize` and `interrupt`. `initialize` is optional.
3. `--session-id` can only be used once per id; `--resume <id>` is the way back in and keeps the same id.
4. `result` for aborted turns has `is_error:true` and the process exits 1 when stdin closes afterwards; the adapter should not treat a non-zero exit after a completed `result` as a crash without checking the last `result`.
5. `system/init` repeats every turn, and its tool/MCP lists can differ between turns (`07` lines 5 vs 16).

## Not verified

- `permission_suggestions` round trip (`updatedPermissions` in an allow response), and editing `updatedInput`.
- Whether `behavior` values other than `allow`/`deny` exist.
- Other control-request subtypes (`set_permission_mode`, `set_model`, `mcp_*`, hooks callbacks, `can_use_tool` for AskUserQuestion or plan mode) and other tool kinds (Edit, WebFetch, MCP tools, subagent tools).
- Concurrent permission requests (parallel tool calls) and request ordering.
- Sending a user message mid-turn; plain-string `content`; image content.
- Behaviour with `--include-partial-messages`, `--include-hook-events`, `--mcp-config` plus `--strict-mcp-config`, `--append-system-prompt-file`, and `--permission-mode` values.
- `--resume` from a different cwd, `--fork-session`, resume after a crash mid-turn, resume of a session that had a pending permission.
- Windows behaviour, large messages, very long turns, SIGTERM or SIGINT handling.
- Other models than Haiku; account-level (e.g. org-managed) permission policy.
- Whether `--permission-prompt-tool stdio` is a supported public flag or an SDK-internal one that could change without notice.
