---
pr: 6466
title: "fix(local-stack): reach the static file service in-network, permalinks via the proxy"
date: 2026-09-16
area: "local-stack"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: internal
source: backfilled
---

# fix(local-stack): reach the static file service in-network, permalinks via the proxy

[#6466](https://github.com/macro-inc/macro/pull/6466), merged 2026-09-16.

## Symptom

On a named local instance (`just run_local --instance <name>`), nothing sets the static file service's URL for its callers or for itself:

- A service storing a file (today: the agent harness re-hosting a Cursor walkthrough artifact) resolves `StaticFileServiceUrl` to its `Environment::Local` default `http://localhost:8100/internal/file`, the single-instance CDN **host** port, which inside a container is the caller itself. Every store fails with `error sending request`.
- The service stamps permalinks with the same host, and nothing on a named instance serves `localhost:8100`; the proxy's `/static-file/*` block is what does.

Both reproduced on two instances today (`artifacts`, `art`) while testing #6435; I had patched them by hand in the generated compose override.

## Root cause

_not recorded_

## Fix

`xtask_local`'s `LocalEnv` now emits `OVERRIDE_STATIC_FILE_SERVICE_URL=http://static-file-service:8080` beside the other in-network `OVERRIDE_*` service URLs, and `STATIC_FILE_SERVICE_URL=http://localhost:<proxy port>/static-file` for the service's permalinks. Only the static file service reads the plain variable; everything else goes through `macro_service_urls`, which honours only the `OVERRIDE_` form, so the two do not collide.

## How it was found

_not recorded_

## Prevention

`cargo test -p xtask_local --features local-stack --lib -- local_env`: the existing in-network override test gained the new key; a new test pins the permalink base to the proxy route and not `:8100`. Verified live on the `artifacts` instance with the same two values set by hand: the harness stored a file through the in-network URL and the browser loaded the resulting permalink through the proxy.

## Prior art

_not recorded_
