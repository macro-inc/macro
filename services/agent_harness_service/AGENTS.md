# agent_harness_service

The single deployed agent backend: sessions, completions, public workspace
MCP, routines, teammates' brain gateways, Macro computers and previews all run
in this process, which only wires domain crates together (`src/lib.rs`
`run()`). Domain logic lives in those crates; never query `crates/importers/import`'s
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
- Advisory locks and lease renewals use dedicated connections, off the
  shared pool: a starved pool lapses live harnesses.
- Routine code-step tokens carry the routine id (their events start no
  routine); dry runs sign `dry_run` too, so every SDK host refuses writes.
- `CODE_EXECUTION_RUNNER`: `remote` (default) or `in_process` (local only,
  needs `DENO_BINARY`); never falls back to in-process.
- Firecracker boots `desired_image`; Docker reads `COMPUTERS_*IMAGE`.
- Keep two tasks, rolling replacement, preview self-ingress on TCP 8111 and
  replica-to-replica mTLS gRPC on TCP 8449 (`agent_harness_rpc`).
- Runtime update (10 s) and release rollout (30 s) passes run everywhere;
  release channel rows decide what rolls. They need `TEAMMATE_RUNTIME_BUCKET`
  in the process's region (Pulumi writes Doppler dev/prd, `lcl_personal` by
  hand; the task role reads only `agent-runtime-bundles/*`). Keep it and
  `TeammateRuntimeBucketUrl`, which enrollments carry, naming one bucket.
- `src/runtime_operations.rs`: `POST /internal/admin` (`TEAMMATES_OPERATOR_KEY`,
  audited) beside the internal-key runtime routes; never answer a presigned URL.
- Span-reading tests share `test_spans::exported_spans()`, the one subscriber.
- `computers/guest.rs`: the only way to an agent computer (no macrod): presence,
  first runtime, `agent.deliver`, browser lease, commands via the runtime bus.

## Checks

- `cargo test -p agent_harness_service` (`SQLX_OFFLINE` unset); add
  `-- --include-ignored` with Deno 2.9.6 on `PATH` for real-runtime routines.
- `just session-log <channel_id>` reads a session's protocol log.

Docs: [computers](../../docs/architecture/macro-computers.md),
[rollout](../../docs/runbooks/firecracker-computers-rollout.md).
