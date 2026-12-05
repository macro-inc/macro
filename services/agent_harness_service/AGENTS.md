# agent_harness_service

The single deployed agent backend: sessions, completions, public workspace
MCP, routines, teammates' brain gateways, Macro computers and previews all run
in this process, which only wires domain crates together (`src/lib.rs`
`run()`). Domain logic lives in those crates; never query `crates/import`'s
tables here.

## Gotchas

- Never add a `mod` to `src/main.rs`: it only installs mimalloc and calls
  `run()`, so tests and the library keep the system allocator.
- Two managed bots, two runtimes: `@coder` (`HARNESS_BOT_ID`) in a Daytona
  sandbox, `@macro` (`INMEM_BOT_ID`) in-process. Check which a bug is about.
- Public MCP calls act as the `ToolCaller` that `mcp_auth_proxy` attached;
  never read a bot id or client name from the request. Spans carry opaque ids
  and tool name/outcome only, never the Macro user id (an email) or arguments.
- Before raising `NEWEST_PROTOCOL_VERSION`, teach
  `every_handshake_describes_the_listed_tools` the new handshake. A new SDK
  host must say how it holds a scoped session's credential. `user_programs.rs`
  caches public `ExecuteCode` modules in Redis (1 day, user-checked) for
  `revise`; `review_origins.rs` wires `StoredReviewOrigins` for owner wakes.
- Advisory locks and harness lease renewals use dedicated connections; keep
  them off the shared pool, or a starved pool lapses live harnesses.
- Routine code-step tokens carry the routine id, so their events never start
  routines; dry runs also sign `dry_run`, so every SDK host refuses writes.
- `COMPUTERS_IMAGE`/`COMPUTERS_AGENT_IMAGE` apply to new computers only.
- Keep two tasks, rolling replacement and preview self-ingress on TCP 8111:
  one replica owns each SSH tunnel and peers forward browser traffic to it.
- The runtime update (10 s) and release rollout (30 s) passes run in every
  environment; release channel rows decide what rolls, and none rolls nothing.
  They need `TEAMMATE_RUNTIME_BUCKET` in the process's region, which the
  Pulumi stack writes into Doppler dev/prd (`local/lcl_personal` by hand); the
  task role reads only `agent-runtime-bundles/*`. Keep it and
  `TeammateRuntimeBucketUrl`, which enrollments carry, naming one bucket.
- `src/runtime_operations.rs` holds the operator's release-channel and
  runtime-update routes, internal key only; answers never carry the bundle's
  presigned URL. The operator runs the fixed guest helper as root (Firecracker
  mTLS, or `docker exec -u 0` locally).
- MCP Events (`src/public_mcp/events.rs`, `events/`; README of
  `crates/webhook`): `macro.events` compiles words into a filter with one
  fast-model call (`compiler.rs`, `compiler_prompt.md`) and subscribes only
  once the caller sends the words back with that filter. Subscriptions live
  in document storage (`dss.rs`); before the KMS seal a subscribe's URL must
  be absolute `http(s)` and the user within 200 subscribes an hour. Streams
  (`stream.rs`) read document storage's live stream as the user, at most
  five per user per process.
- rmcp's own logs of error responses and of a stream closed mid-drain are
  dropped by callsite (`DROPPED_RMCP_CALLSITES`, `src/mcp_response_errors.rs`,
  pinned to rmcp 3.9.0's lines; the test checks the first). Each MCP handler
  logs its errors with `log_error_response`; move the rules on an rmcp upgrade.
- Span-reading tests share `test_spans::exported_spans()`, the one subscriber.
- `computers/guest.rs` (claim, `/computers/guest/ws`): public, dark; renewal closes 4401/4409.

## Checks

- `cargo test -p agent_harness_service` (`SQLX_OFFLINE` unset); add
  `-- --include-ignored` with Deno 2.9.6 on `PATH` for real-runtime routines.
- `just session-log <channel_id>` reads a session's protocol log.

Docs: [computers](../../docs/architecture/macro-computers.md),
[rollout](../../docs/runbooks/firecracker-computers-rollout.md).
