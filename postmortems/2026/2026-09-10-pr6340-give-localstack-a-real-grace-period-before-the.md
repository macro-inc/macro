---
pr: 6340
title: "fix(local-stack): give LocalStack a real grace period before the health gate"
date: 2026-09-10
area: "local-stack"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
severity: internal
source: enriched
---

# fix(local-stack): give LocalStack a real grace period before the health gate

[#6340](https://github.com/macro-inc/macro/pull/6340), merged 2026-09-10.

## Symptom

Local stack startup reported that LocalStack was unhealthy before the service finished a
slow cold boot.

## Root cause

The faster localhost probe made the 15-second start period and five retries run out in
about 65 seconds. LocalStack took about 87 seconds while its certificate lookup was
delayed by DNS.

## Fix

`tooling/xtask/crates/xtask_local/src/local/gen_compose.rs` increases the LocalStack
grace period to 180 seconds and probes every two seconds during that period. The health
gate can recognize readiness before counting early failures against the retry limit.

## How it was found

Two cold starts failed the infrastructure health gate, and a container startup trace
measured 87.4 seconds to readiness.

## Prevention

No new regression test added.

## Prior art

- [#6337](https://github.com/macro-inc/macro/pull/6337): Replaces the DNS-dependent probe with the faster loopback check.
