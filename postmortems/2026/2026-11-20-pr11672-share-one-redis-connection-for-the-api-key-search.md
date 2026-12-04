---
pr: 11672
title: "fix(search): share one Redis connection for the API-key search bucket"
date: 2026-11-20
area: "search"
crates:
  - "document_storage_service"
  - "rate_limit"
paths:
  - "crates/rate_limit/AGENTS.md"
  - "crates/rate_limit/Cargo.toml"
  - "crates/rate_limit/src/outbound/redis.rs"
  - "crates/rate_limit/src/outbound/redis/test.rs"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(search): share one Redis connection for the API-key search bucket

[#11672](https://github.com/macro-inc/macro/pull/11672), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Each draw from the API-key search bucket (#11620) opened its own Redis connection. On dev, a burst of 230 concurrent API-key searches opened one connection per draw: the cache's new connections jumped from about 20 a minute to 334, while Redis itself stayed under 1% CPU. Draws took a 386 ms median and up to 900 ms instead of the 1-7 ms they take when idle, and 11 of 339 went past the 500 ms timeout, so those searches ran without the bucket's answer. A burst like that is exactly what the bucket is for.

## Fix

- `crates/rate_limit`: the token bucket's Redis operations run on a `redis::aio::ConnectionManager`, one multiplexed connection that reconnects when it drops, instead of a connection per take on a `redis::Client`. The crate's `redis` dependency enables `connection-manager`.
- `document_storage_service` builds that manager once at startup with `get_connection_manager_lazy`, as email_service's Gmail request gate holds one. It connects on the first draw, so the allowance adds no startup dependency on Redis (DSS still awaits Redis at startup for its agent session log consumer), and a draw that cannot reach Redis still fails open after 500 ms.
- A Redis test pins that concurrent takes all run on the manager's one connection.
- Behavior change during a Redis outage: the manager waits out its reconnect (the default config, as the Gmail gate uses), so each API-key draw fails open at the 500 ms timeout. Before, a refused connection failed a draw at once.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
