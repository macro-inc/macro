# agent_harness_service

## What it is

The single deployed agent backend: agent sessions, chat/completions, public
workspace MCP, routines, agent teammates' brain gateways, Macro computers and
SSH/HTTP previews all run in this process. It wires domain crates together;
the domain logic lives in them.

## Start here

- `src/lib.rs`: composition root (`run()`); every module lives in the library.
- `src/api.rs`: agent-session HTTP API, mounted from each domain crate's router.
- `src/model_providers/`: per-runtime adapters (Cursor, macrod, in-memory).
- `src/public_mcp/tool_service.rs`: public MCP tools and handshakes.
- `src/code_mode.rs`: code execution hosts and their credentials (`SdkHost`).
- `src/scheduling.rs`: routine routes and background workers.
- `src/computers.rs`: Macro computer fleet operator wiring.
- `src/anthropic_gateway.rs`, `src/brain_gateways.rs`: `/anthropic` and
  `/brain/*` routes on the egress listener.

## Scope

- Owns: process wiring, listeners, config, background loops.
- Not here: session domain → `crates/agent_harness`, `crates/agent_session`,
  `crates/agent_changes`, `crates/agent_egress`, `crates/agent_inmem`,
  `crates/agent_trigger`, `crates/folds/agent_fold`; runtime-specific agent
  logic → `crates/codex_connection`; brain policy → `crates/brain_gateway`;
  routines → `crates/scheduled_action`; previews → `crates/agent_preview`;
  import consent and retries → `crates/import` (never query its tables here).

## Recipes

- Add a session route: the domain crate's `inbound::axum_router` → `src/api.rs`.
- Add a runtime provider: `src/model_providers/<provider>.rs` →
  `src/model_providers/mod.rs` → `src/lib.rs`.
- Read a session's protocol log: `just session-log <channel_id>` (this justfile).

## Checks

- `cargo test -p agent_harness_service` (`SQLX_OFFLINE` unset); add
  `-- --include-ignored` with Deno 2.9.6 on `PATH` for real-runtime routine code.
- `just check` here (`SQLX_OFFLINE=true cargo check`).
- `just run-local`: needs `DAYTONA_API_KEY`, `DAYTONA_SNAPSHOT`, `GITHUB_TOKEN`.

## Gotchas

- Never add a `mod` to `src/main.rs`: it only installs mimalloc and calls
  `run()`, so tests and the library keep the system allocator.
- Two managed bots, two runtimes: `@coder` (`HARNESS_BOT_ID`) in a Daytona
  sandbox, `@macro` (`INMEM_BOT_ID`) in-process. Check which a bug is about.
- Public MCP calls act as the `ToolCaller` that `mcp_auth_proxy` attached; never
  read a bot id or client name from the request. Spans and analytics carry
  opaque ids and tool name/outcome only: never the Macro user id (an email),
  arguments or results.
- Code-mode clients get only `ExecuteCode`/`DescribeCodeTools`/`ReadCodeDocs`;
  ChatGPT gets direct tools. Before raising `NEWEST_PROTOCOL_VERSION`, teach
  `every_handshake_describes_the_listed_tools` the new handshake.
- A new SDK host must say how it holds a scoped session's credential, or
  `every_sdk_host_holds_a_scoped_credential_to_its_scope` fails.
- Advisory locks and harness lease renewals use dedicated connections; keep them
  off the shared pool, or a starved pool lapses live harnesses.
- Routine code-step tokens carry the routine id, so their events never start
  routines; dry runs also sign `dry_run`, so every SDK host refuses writes.
- `COMPUTERS_IMAGE`/`COMPUTERS_AGENT_IMAGE` apply to new computers only;
  existing ones move only through an image upgrade.
- A person's take-over of an agent's computer is enforced by the guest display
  gate (`nix/macro-box/files/macro-agent-xgate.py`); the agent keeps running.
- Keep two tasks, rolling replacement and preview self-ingress on TCP 8111: one
  replica owns each SSH tunnel and peers forward browser traffic to it.
- Span-reading tests share `test_spans::exported_spans()`, the one subscriber.

## Related

- Rules: `.agents/rules/rust/architecture.md`,
  `.agents/rules/config-and-service-urls.md`
- Docs: [README](README.md), [sessions](../../docs/runbooks/agent-sessions.md),
  [consolidation](../../docs/guides/consolidate-agent-services.md),
  [runtimes](../../docs/runbooks/agent-harness-runtimes.md),
  [computers](../../docs/architecture/macro-computers.md)
  ([rollout](../../docs/runbooks/firecracker-computers-rollout.md),
  [local](../../docs/development/running-locally.md#macro-computers)),
  [MCP surfaces](../../docs/architecture/mcp-surfaces.md),
  [teammates](../../docs/design/agent-teammates.md)
  ([CAPTCHA](../../docs/design/agent-teammates-captcha.md))
