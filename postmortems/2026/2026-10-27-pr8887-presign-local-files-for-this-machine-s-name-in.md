---
pr: 8887
title: "fix(local): presign local files for this machine's name in static stacks"
date: 2026-10-27
area: "local"
crates: []
paths:
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: internal
source: enriched
---

# fix(local): presign local files for this machine's name in static stacks

[#8887](https://github.com/macro-inc/macro/pull/8887), merged 2026-10-27.

## Symptom

Presigned files from a local static frontend could fail with `ERR_CONNECTION_REFUSED` in a browser on another machine.

## Root cause

`LOCAL_AWS_PUBLIC_URL` used the frontend's `localhost` origin, which pointed the browser back at its own machine.

## Fix

`local_env.rs` uses `frontend::https_origin` for the public storage endpoint and derived document URL base. The URLs now use the stack machine's hostname and proxy port.

## How it was found

_not recorded_

## Prevention

`xtask_local/src/local/local_env/test.rs` covers the hostname-based origin.

## Prior art

- [#6466](https://github.com/macro-inc/macro/pull/6466): Routed local file URLs through the proxy.
