# ai_tools

## What it is

Part of AI: assembles every domain crate's AI tools into the one
`AsyncToolCollection` every AI surface (chat, agent sessions, MCP) calls
through, plus cross-cutting tools with no single domain owner (search, deferred
execution, display, self-knowledge, memory) and the import writers that create
Macro entities for the import crates.

## Start here

- `src/lib.rs`: the composition point; imports each domain crate's
  `inbound::toolset` and builds the collection and frontend schema set.
- `src/build_context.rs` + `src/tool_context.rs`: building per-host tool context.
- `src/search.rs`, `src/search_tools.rs`, `src/deferred.rs`: cross-domain tools.
- `src/import_workspace.rs`: `ToolEntityCreator`, the import crate's
  `WorkspaceWriter` (folders, documents, tasks, databases as Macro AI).
- `src/import_trackers.rs`, `src/crm_import.rs`: tracker and CRM import writers.
- `src/import_jobs.rs`: `ImportJobs`, which every host hands over at shutdown so
  running imports move to another process.

## Scope

- Owns: toolset assembly, cross-domain tools, and the import writers.
- Not here: a domain's own tools → that crate's `inbound::toolset`; import
  planning and retries → `crates/import`.

## Boundaries

- Depends on: nearly every domain crate with tools, plus `ai_toolset`,
  `ai_billing`, `web_search`, `attachment`, `static_file`.
- Used by: `services/document_storage_service`,
  `services/agent_harness_service` (sessions, cognition and public MCP).

## Recipes

- Add a tool to a domain: implement it in that crate's `inbound::toolset`; it is
  picked up through `src/lib.rs`.
- Add a cross-domain tool: a module in `src/` → register it in `src/lib.rs` →
  regenerate schemas (Checks).

## Checks

- `cargo test -p ai_tools` (`SQLX_OFFLINE` unset).
- After adding or changing a tool: `cargo run -p ai_tools --bin gen_tool_schemas`
  and `--bin gen_ai_request_schemas` to refresh the frontend schemas.

## Gotchas

- Removed tools keep only their schema (`schemas::subagent`,
  `schemas::read_activity`) so saved chats still render. Legacy-chat parsing
  stays in `src/frontend_compat.rs`; never merge it into provider schemas.
- Session user-tool finishers authorize the final edited arguments after review;
  never approve one draft and execute a changed one.
- `DisplayResults` readers render the decoded result, never the arguments.
- Import writers act as Macro AI for the user through each owning domain
  service, never another crate's repository. Personal imports get an exact
  sharing override before insertion and omit teammate assignees, with the same
  verdict on every retry.
- Keep import failures typed and scoped: transient storage or service outages
  stay retryable and run-wide; only a truly missing recorded table or target
  ends a source. An outage must never invalidate a live copy.
- Import access tests run the real `ToolEntityCreator` → owning service →
  Postgres path (`src/tool_context/test/import_link_access.rs`); mock external
  endpoints, never permission resolution.

## Related

- Rules: `.agents/rules/rust/architecture.md`
- Skill: `create-ai-tool`; docs: `crates/import/AGENTS.md`
