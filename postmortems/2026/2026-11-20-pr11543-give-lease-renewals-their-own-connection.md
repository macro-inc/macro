---
pr: 11543
title: "fix(agent_harness_service): give lease renewals their own connection"
date: 2026-11-20
area: "agent_harness_service"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent_harness_service): give lease renewals their own connection

[#11543](https://github.com/macro-inc/macro/pull/11543), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Each replica renews its harness presence leases (30 s) every 10 s with one upsert. The upsert takes a connection from the shared 30-connection pool with sqlx's default 30 s acquire wait, as long as the lease. A renewal that queues behind a burst of other work lets every lease the replica holds lapse, and live harnesses read offline while their sockets are fine.

The first commit reproduces it: a SQL test holds the only connection of the presence's pool and expects a renewal to extend the lease within 10 s; it times out on the base branch.

## Fix

- `PgHarnessPresence` renews on its own one-connection pool to the same database (built lazily from the shared pool's connect options, like the computer presence lock pool), with a 5 s acquire timeout and a 5 s `statement_timeout`. A stalled renewal fails while the next one can still land within the lease.
- A renewal cut off by that bound closes its connection instead of returning it: sqlx pings a returned connection with no bound, so a silent socket would hold the pool's only slot. Reproduced red with a proxy that silences the connection mid-query.
- Connects and disconnects stay on the shared pool.
- The `harness.presence.renew` span (from #11539) also records a timed-out renewal as `error`.
- Cost: one more Postgres connection per replica. No schema or config change.
- `services/agent_harness_service/AGENTS.md` lists the extra connection.


Macro: MACRO-5062

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
