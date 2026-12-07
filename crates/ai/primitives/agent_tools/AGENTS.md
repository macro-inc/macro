# agent_tools

Assembles every domain crate's `inbound::toolset` into the one
`AsyncToolCollection` (`src/lib.rs`), plus cross-domain tools and the import
writers. A domain's own tools live in that crate; import planning and retries
live in `crates/importers/import`.

## Checks

- `cargo test -p agent_tools` (`SQLX_OFFLINE` unset).
- After adding or changing a tool: `cargo run -p agent_tools --bin gen_tool_schemas`
  and `--bin gen_ai_request_schemas` to refresh the frontend schemas.

## Gotchas

- `TaskPropertiesAdapter` routes automated status intents through `PropertiesService::transition_task_status`; category defaults, hidden-review fallback, and unavailable actions stay in the properties domain.
- Set an imported task's Status during creation so rejection triggers cleanup; on replay, apply Status strictly before best-effort optional properties.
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
- Every host hands `ImportJobs` over at shutdown so running imports move to
  another process.

## Related

- Skill: `create-ai-tool`; `crates/importers/import/AGENTS.md`
