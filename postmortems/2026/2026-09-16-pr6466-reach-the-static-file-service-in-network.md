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
source: enriched
---

# fix(local-stack): reach the static file service in-network, permalinks via the proxy

[#6466](https://github.com/macro-inc/macro/pull/6466), merged 2026-09-16.

## Symptom

File uploads from service containers on named local instances failed, and generated permalinks used an unreachable localhost port.

## Root cause

The instance environment omitted both the internal static-file service override and the public permalink base, leaving single-instance defaults in use.

## Fix

In `xtask_local/src/local/local_env.rs`, point container clients at the service's internal address. Use the named instance's proxy port and `/static-file` for public permalinks.

## How it was found

The upload and permalink failures were reproduced on two named local instances.

## Prevention

`local_env/test.rs` checks the internal override and that public permalinks use the instance proxy.

## Prior art

None found.
