---
pr: 11120
title: "fix(email-e2e): hold service ports, raise the open-file limit and retry image downloads"
date: 2026-11-17
area: "email-e2e"
crates:
  - "email_e2e"
  - "gmail_emulator"
  - "outlook_emulator"
  - "sync-service"
paths:
  - ".github/workflows/email_e2e.yml"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/src/aws.rs"
  - "crates/email_e2e/src/bin/email_e2e_stacks.rs"
  - "crates/email_e2e/src/focus.rs"
  - "crates/email_e2e/src/host.rs"
  - "crates/email_e2e/src/host/test.rs"
  - "crates/email_e2e/src/lambda.rs"
  - "crates/email_e2e/src/lib.rs"
  - "crates/email_e2e/src/macro_services.rs"
  - "crates/email_e2e/src/recording_proxy.rs"
  - "crates/email_e2e/src/stack.rs"
  - "crates/email_e2e/src/stack/calendar_reads.rs"
  - "crates/email_e2e/src/tls.rs"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/outlook_emulator/src/lib.rs"
  - "docker/sync-service.Dockerfile"
  - "services/sync-service/AGENTS.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/email_e2e_opensearch.sh"
severity: user-facing
source: backfilled
---

# fix(email-e2e): hold service ports, raise the open-file limit and retry image downloads

[#11120](https://github.com/macro-inc/macro/pull/11120), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

The email end-to-end suites failed on `main` for reasons outside the code they test.

- **A browser shard ran out of local ports, then out of open files.** Every bind of port 0 returned `EADDRINUSE`, then the stack server hit `EMFILE`, and every test left in the shard failed.
  - The cause was the harness's own port pick. It found a free port for the API by binding port 0 and letting it go. It then bound the recording proxy for the API on another port 0 before the API started.
  - When ports are scarce, the kernel can hand the proxy the port that was just let go. The proxy then forwards every request, starting with the health check, to itself. Each turn opens a new connection and none is ever answered.
  - Locally, one request to a proxy aimed at itself opened 15,000 sockets in 3 s. On the runner the shard peaked at 57,000 sockets, about twice the 28,232 ports in the range.
- **A stack that failed to start said nothing about what the machine had left.**
- **Two image downloads failed with no retry:**
  - one OpenSearch `docker build` in the search job timed out;
  - in the full-stack tier, `worker-build` downloads binaryen once with no retry, and that download failed.

## Fix

- **`crates/email_e2e/src/host.rs`** is new:
  - `free_port` returns a `ReservedPort`, which keeps a listening socket on `0.0.0.0` until `release()`. Each service start releases it just before spawning the service, so no listener the harness binds in between can take the port. The address is `0.0.0.0` because that is where the services listen; the old check covered only loopback.
  - `local_listener` binds the harness's own port-0 listeners, with a backlog of 1024. Neither function sets `SO_REUSEADDR`: on Linux it changes nothing for port 0, and on macOS it would let the kernel hand out a held port.
  - When the kernel has no local port left, both functions try again after 0.5, 1, 2 and 4 s (5 tries).
  - `raise_open_file_limit` raises the soft `RLIMIT_NOFILE` to 65536. `email_e2e_stacks` calls it at startup and stops if it cannot, naming which limit to raise.
  - `resources()` reports the process's open files against its limit, the kernel's TCP socket counts (`inuse`, `tw`) and the local port range. `Stack::start_with` attaches it to every start failure.
- **The harness's port-0 listeners all use `local_listener`.** That includes the Gmail and Outlook emulators, which gain a sync `start_with_listener(listener, …)`; `start_on` now delegates to it. A service that finds its port taken is started again on another port up to 5 times (was 3, all within 0.6 s), with the same waits.
- **The OpenSearch image build** in the email e2e workflow generator is tried 3 times, 15 s and then 30 s apart.
- **`docker/sync-service.Dockerfile`** fetches wasm-opt, esbuild and wasm-bindgen into the paths in `worker-build`'s cache that it checks first:
  - Downloads use `curl --retry`. Each tool unpacks next to its final path and is moved into place in one step.
  - A `sharing=locked` BuildKit cache mount keeps the tools between builds.
  - wasm-opt (129) and esbuild (0.28.0) are pinned to the versions `worker-build` 0.8.1 uses; wasm-bindgen follows `Cargo.lock`.
- **Docs:** new gotchas in `crates/email_e2e/AGENTS.md` and `services/sync-service/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `.github/workflows/email_e2e.yml`

## Prior art

_not recorded_
