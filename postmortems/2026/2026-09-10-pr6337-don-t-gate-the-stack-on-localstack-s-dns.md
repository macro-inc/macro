---
pr: 6337
title: "fix(local-stack): don't gate the stack on LocalStack's DNS-dependent healthcheck"
date: 2026-09-10
area: "local-stack"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
severity: internal
source: enriched
---

# fix(local-stack): don't gate the stack on LocalStack's DNS-dependent healthcheck

[#6337](https://github.com/macro-inc/macro/pull/6337), merged 2026-09-10.

## Symptom

Local stack startup stopped at the infrastructure phase with the LocalStack container reported unhealthy.

## Root cause

The image's healthcheck used a CLI probe that required public DNS. Without resolution the probe took about 40 seconds and exceeded its 10-second timeout.

## Fix

The Compose generator in `xtask_local/src/local/gen_compose.rs` supplies a readiness check against the loopback HTTP endpoint. That checks the service without external DNS.

## How it was found

Container logs showed DNS failures, and timing the image probe and loopback endpoint inside the container isolated the delay.

## Prevention

No new regression test added.

## Prior art

None found.
