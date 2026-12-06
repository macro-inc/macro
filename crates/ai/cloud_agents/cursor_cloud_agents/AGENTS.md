# cursor_cloud_agents

An ACP agent backed by Cursor cloud agents: one ACP session is one Cursor
agent, one `session/prompt` is one Cursor run, and the run's SSE stream becomes
ACP `session/update` notifications as it arrives. The `src/lib.rs` doc comment
is the map. The per-user Cursor API key lives in `crates/ai/cloud_agents/cursor_api_key`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Gotchas

- Read `REPLAY.md` before touching `domain/journal.rs`,
  `outbound/postgres_journal.rs` or `replay.rs`. Its migration-rollout
  section covers a one-time consolidation into
  `20260906060601_cursor_session_replay`; never reset or DOWN-migrate a
  database with journal history without reading it.
- Translation is a pure state machine fed one event at a time
  (`domain/translate.rs`, mirroring `agent_fold`'s `FoldMachine`); keep new
  logic there, not in `api.rs` or `inbound/acp.rs`. A new SSE event kind gets
  a fixture under `fixtures/` and the replay snapshot tests.
- Cursor answers transient statuses (429, 408, 5xx such as `503 Server at
  capacity`) on any call. JSON reads and the run list retry them through
  `get_for_text` (`READ_RETRY_BACKOFF`); the run poll and SSE stream keep
  their own recovery. Of the POSTs only the two that start a turn retry
  (`TURN_START_RETRY_BACKOFF`), so cancel and archive fail fast.
- Prompt images keep the prompt text, try up to eight unique links within a
  ten-second budget, and send at most five images of 15 MiB each. Fetches
  disable proxies, validate literal addresses and connection-time DNS
  answers, and check each redirect.
- Stop cancels image resolution and journals the prompt as aborted without
  creating remote work. Fetch failures leave links as text; never log link
  URLs or image bytes. Images are journaled as ACP image blocks for replay.

## Checks

- `cargo test -p cursor_cloud_agents_core -p cursor_cloud_agents_inbound -p cursor_cloud_agents_outbound -p cursor_cloud_agents_cli` (`SQLX_OFFLINE` unset; default features
  include `postgres`); `--no-default-features` covers the in-memory path.
