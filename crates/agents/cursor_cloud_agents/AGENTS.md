# cursor_cloud_agents

## What it is

Part of agent sessions: an ACP agent backed by Cursor cloud agents — one
ACP session is one Cursor *agent*, one `session/prompt` is one Cursor
*run*, and the run's SSE stream is translated into ACP `session/update`
notifications as it arrives.

## Start here

- `src/lib.rs`: the hexagonal layout (`domain`/`api`/`inbound`/`outbound`) —
  read this doc comment first, it's the map.
- `core/src/translate.rs`: the Cursor→ACP event translation state machine
  (`TranslateMachine`), mirroring `agent_fold`'s `FoldMachine`.
- `core/src/service.rs`: ties a prompt to a run.
- `core/src/prompt_image.rs` + `outbound/src/http_prompt_images.rs`: convert
  pasted public raster-image links and ACP images into Cursor prompt images.
- `outbound/src/api.rs` (`outbound/src/api/`): the Cursor cloud REST + SSE client.
- `inbound/src/acp.rs`: newline-delimited JSON-RPC ACP adapter (stdio or
  in-process duplex pipe).
- `outbound/src/postgres_journal.rs`: the hosted session journal (Postgres);
  `core/src/memory_journal.rs` for standalone/tests.
- `REPLAY.md`: the native journal, recovery, and migration-rollout contract —
  read before touching `domain/journal.rs` or `outbound/postgres_journal.rs`.

## Scope

- Owns: the Cursor REST/SSE client, the Cursor event→ACP translation, the ACP
  JSON-RPC adapter, and (behind the default `postgres` feature) the hosted
  session journal.
- Not here: the per-user Cursor API key and its encryption →
  `crates/agents/cursor_api_key`.

## Boundaries

- Depends on: `cursor_api_key` (indirectly, via callers), `agent_session`
  (`postgres` feature), `agent_runtime_protocol`, `static_file_service_client`.
- Used by: `agent_harness`, `authentication_service`, `agent_harness_service`.

## Recipes

- Handle a new Cursor SSE event kind: `core/src/event.rs` →
  `core/src/translate.rs` → add a fixture under `fixtures/` → the snapshot
  tests in `core/src/replay/test.rs` / `inbound/src/acp/test.rs`.
- Add a Cursor REST call: `outbound/src/api.rs` → its submodule under `outbound/src/api/` →
  the matching `domain::ports` trait.
- Change journal recovery/replay behavior: read `REPLAY.md` first, then
  `core/src/journal.rs` → `outbound/src/postgres_journal.rs` → `core/src/replay.rs`.

## Checks

- `cargo test -p cursor_cloud_agents_core -p cursor_cloud_agents_inbound -p cursor_cloud_agents_outbound -p cursor_cloud_agents_cli` (`SQLX_OFFLINE` unset; default features
  include `postgres`).
- `cargo test -p cursor_cloud_agents_core -p cursor_cloud_agents_inbound -p cursor_cloud_agents_outbound -p cursor_cloud_agents_cli --no-default-features` for the in-memory
  path only.

## Gotchas

Prompt image resolution preserves the prompt text, tries up to eight unique links
within a ten-second budget, and sends at most five images of 15 MiB each.
HTTP resolution disables proxies, validates literal addresses and connection-time
DNS answers, and checks each redirect. Stop cancels resolution and journals the prompt as aborted
without creating remote work. Fetch failures leave links as text; never log link URLs
or image bytes. Images are journaled as ACP image blocks for live display and replay.

- `REPLAY.md`'s migration-rollout section documents a one-time consolidation
  of four old migrations into `20260906060601_cursor_session_replay`; don't
  reset or DOWN-migrate a database that already has journal history without
  reading it first.
- Cursor answers transient statuses (429, 408, 5xx such as `503 Server at
  capacity`) on any call. JSON reads and the run list retry them through
  `get_for_text` (`READ_RETRY_BACKOFF`); the run poll and SSE stream keep
  their own recovery. Of the POSTs only the two that start a turn retry
  (`TURN_START_RETRY_BACKOFF`), so cancel and archive fail fast.
- `#![deny(missing_docs)]` applies to every public item.
- Translation is a pure state machine fed one event at a time — keep new
  logic in `domain/translate.rs`, not in `api.rs` or `inbound/acp.rs`.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
