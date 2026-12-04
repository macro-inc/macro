# agent-session-view

## What it is

Part of agent sessions: a read-only CLI that renders one session's ACP log
(`agent_session_log`) as a self-contained HTML timeline of model rounds, tool
calls, gaps and failures, or as Markdown for agents, to find out why a session
was slow or wrong.

## Start here

- `agent-session-view`: the CLI (Python stdlib only); `--help` lists every flag.
- `template.html`: the viewer; the export is inlined as `__SESSION_JSON__`.
- `markdown_export.py`: `--markdown` and `--query` output.
- `datadog_spans.py` + `turn_context.py`: `--datadog` spans and what the model
  had in each turn.
- `reconstruct.py` + `asv_reconstruct.rs`: `--reconstruct`, each turn's
  reproducible prompt parts rebuilt by the commit that served it.

## Recipes

- Render: `tooling/agent-session-view/agent-session-view <session-id>` (prod;
  `--env dev` for dev). Output lands in `~/.cache/agent-session-view/`.
- Re-render without a database: `--save-json` once, then `--from-json`.
- Many sessions for agents: `--markdown` or `--query`; how to analyse them is in
  the `agent-session-analysis` skill.
- Tool durations and model calls: `--datadog` with `DD_API_KEY` and
  `DD_APP_KEY`; spans are kept 15 days.
- Literal prompt parts: `--reconstruct` on a `--datadog` render. Needs `gh`, AWS
  read access and a Rust build per commit (slow the first time; set
  `ASV_BUILD_WRAPPER` to queue or `nice` it).
- Share a page: `--serve PORT` (no auth: session logs are user content).

## Checks

- `python3 -m unittest discover tooling/agent-session-view` (stdlib only).
- After changing `asv_reconstruct.rs`, run `--reconstruct` on a recent prod
  session and see every rebuilt part "verified".
- Render one export with `--from-json` and again with `--markdown`.

## Gotchas

- Prod reads go to the read replica through an SSM port-forward, looked up by
  name at run time; keep instance ids and database hostnames out of the repo.
- Every query runs with `default_transaction_read_only=on`. Session logs are
  user content: keep exports out of the repository.
- Frame times come from each row's UUIDv7 `id`, never `created_at`: frames are
  buffered up to 1.5 s and flushed together.
- Only names, counts and sizes are read from spans, never prompt or message text.
- Eager tool names come from `EAGER_TOOLS` (`crates/ai_tools/src/lib.rs`) and
  `EAGER_INTERNAL_MCP_TOOLS` (`crates/agent_inmem/src/rig_engine.rs`); renaming
  either means updating `EAGER_SOURCES` in `turn_context.py`.
- No span carries a version: the deploy commit is found from the ECS task family
  and the release run, and labelled "inferred" when guessed.
- `asv_reconstruct.rs` must compile at old commits: use only long-lived public
  items, and fail loudly when one moved rather than guess.

## Related

- Docs: `crates/agent_session/README.md` (telemetry fields)
- Skill: `agent-session-analysis`
