# agent-session-view

A read-only CLI (Python stdlib only; `--help` lists every flag) that renders one
agent session's ACP log as an HTML timeline, or as Markdown for agents, to find
out why a session was slow or wrong. Analysis workflow: the
`agent-session-analysis` skill; telemetry fields: `crates/ai/sessions/agent_session/README.md`.

## Recipes

- Render: `tooling/agent_session_view/agent-session-view <session-id>` (prod;
  `--env dev` for dev; `--dsn <postgres-url>` for a local Postgres stack without
  Doppler/SSM). Child subagent sessions (`parent_session_id = <id>`), `ai_usage`,
  and `agent_session_notification` rows load automatically. Re-render offline:
  `--save-json` once, then `--from-json`.
- `--datadog` (needs `DD_API_KEY`, `DD_APP_KEY`) adds tool durations and model
  calls (for root and child sessions); spans are kept 15 days. `--reconstruct`
  on a `--datadog` render rebuilds each turn's prompt parts; it needs `gh`, AWS
  read access and a Rust build per commit (set `ASV_BUILD_WRAPPER` to queue or
  `nice` it).
- `--serve PORT` has no auth: session logs are user content.

## Checks

- `python3 -m unittest discover tooling/agent_session_view`.
- After changing `asv_reconstruct.rs`, `--reconstruct` a recent prod session
  and see every rebuilt part "verified".
- Render one export with `--from-json` and again with `--markdown`.

## Gotchas

- Prod reads go to the read replica through an SSM port-forward looked up by
  name at run time; keep instance ids and database hostnames out of the repo.
- Every query runs with `default_transaction_read_only=on`; keep exports out of
  the repository.
- Frame times come from each row's UUIDv7 `id`, never `created_at`: frames are
  buffered up to 1.5 s and flushed together.
- Only names, counts and sizes are read from spans, never prompt or message text.
- Eager tool names come from `EAGER_TOOLS` (`crates/ai/primitives/agent_tools/src/lib.rs`) and
  `EAGER_INTERNAL_MCP_TOOLS` (`crates/ai/sessions/agent_inmem/src/rig_engine.rs`); renaming
  either means updating `EAGER_SOURCES` in `turn_context.py`.
- No span carries a version: the deploy commit is found from the ECS task family
  and the release run, and labelled "inferred" when guessed.
- `asv_reconstruct.rs` must compile at old commits: use only long-lived public
  items, and fail loudly when one moved rather than guess.
