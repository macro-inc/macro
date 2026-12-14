# code_execution_service

## What it is

Runs every code-mode program for the agent harness: `code_execution_rpc`'s
gRPC server (port 8449, mTLS, harness only) over `DenoEnvironment` on
`BwrapLauncher`, behind `Capacity`. `/health` (8080) is 503 until the startup
self-test passes. Design: [code execution](../../docs/architecture/code-execution.md);
infra: `infra/stacks/code-execution-service`.

## Checks

- `just rust-test -p code_execution_service`; `just code-sandbox-test` (Docker)
  runs `tests/` in a privileged container: sandbox, the runtime's launcher
  suite, the audit probes, escalation and latency

## Gotchas

- It only starts under `docker/code_execution_service/entrypoint.sh`
  (privileged container, private cgroupns, read-only root): the entrypoint
  delegates the cgroup tree, masks `/proc/sys`, `/sys` and `/dev`, and
  execs `code_sandbox_spawner` as PID 1 (uid 10001, only
  CAP_SETUID/CAP_SETGID), which starts the service with no capability and
  every bwrap on its request (`code_execution_sandbox::spawner`). Without
  the spawner startup fails. `main` claims the spawner's socket first:
  keep it first. Never give the service a capability back, and keep the
  spawner's request format fixed (slot uid, bwrap argv, six fds).
- Its only secret is its own `INTERNAL_RPC_*` leaf, which `internal-pki`
  writes; `Config` needs no Doppler value (`doppler_bootstrap.rs` checks
  that until its project exists). Never give it harness secrets, database
  or Redis URLs, or a hand-set Doppler value.
- `EndpointGuard` runs only runs whose SDK hosts are a subset of its own
  `sdk_endpoints()` (same URLs and web app origin; fewer hosts is a deploy
  window): it must read the same service URLs as the harness
  (`xtask_local` test `the_code_execution_service_sees_the_harness_sdk_hosts`).
- Paths are fixed by the image (`config.rs`): Deno at `/usr/local/bin/deno`,
  bwrap at `/usr/bin/bwrap`, `code_sandbox_init` next to the binary.
- The self-test exits the process if a probe gets out; don't weaken it to
  make a host boot. Hosts with `kernel.apparmor_restrict_unprivileged_userns=1`
  fail it (`docs/development/running-locally.md`).
