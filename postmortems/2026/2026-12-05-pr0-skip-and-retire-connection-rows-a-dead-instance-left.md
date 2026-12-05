---
pr: 0
title: "fix(connection_gateway): skip and retire connection rows a dead instance left behind"
date: 2026-12-05
area: "connection_gateway"
crates:
  - "connection_gateway"
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/cognition/api/context/test.rs"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/connection_gateway_service/AGENTS.md"
  - "services/connection_gateway_service/README.md"
  - "services/connection_gateway_service/scripts/stale_connections.rs"
  - "services/connection_gateway_service/src/constants.rs"
  - "services/connection_gateway_service/src/main.rs"
  - "services/connection_gateway_service/src/model/connection.rs"
  - "services/connection_gateway_service/src/model/connection/tests.rs"
  - "services/connection_gateway_service/src/service/connection.rs"
  - "services/connection_gateway_service/src/service/connection/fake.rs"
  - "services/connection_gateway_service/src/service/connection/test.rs"
  - "services/connection_gateway_service/src/service/dynamodb.rs"
  - "services/connection_gateway_service/src/service/dynamodb/tests.rs"
  - "services/connection_gateway_service/src/service/gateway_registry.rs"
  - "services/connection_gateway_service/src/service/gateway_registry/test.rs"
  - "services/connection_gateway_service/src/service/mod.rs"
  - "services/connection_gateway_service/src/service/sender.rs"
severity: user-facing
source: written
---

# fix(connection_gateway): skip and retire connection rows a dead instance left behind

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

The dev gateway logged `failed to publish message to redis` (error: timed
out) about two million times every six hours, one line per connection row on
each send. Sends to those entities waited out the relay's timeout, and
receipts counted deliveries to sockets that no longer existed. Prod ran the
same code with a small table and logged a few thousand a week.

## Root cause

Only the instance holding a socket deletes its rows (`remove_connection` on
close). An instance that is stopped by a deploy or crashes deletes nothing,
the table has no TTL, and nothing else removed a row, so every restart left
its rows forever. On dev one entity collected about 1,700 rows. Each send to
it published once per row on one multiplexed Redis connection
(`service/sender.rs`), the publishes timed out behind each other, and each
failure logged its own error.

## Fix

Each row names the instance that wrote it (`gateway_id`), and instances
heartbeat into the same table under PK `gateway_registry`
(`service/gateway_registry.rs`). A send skips rows of an instance the registry
shows dead, or long forgotten, and conditionally deletes them (at most 128 per
send) alongside the relay. Rows from before this change count as dead once a
registered instance has been up an hour. Nothing is judged when the registry
read is stale, an instance whose own heartbeat lapsed long enough to be taken
for dead drops its sockets so their clients reconnect, and relay failures log
once per send.

## How it was found

Log volume in Datadog, then a read-only scan of the dev connection table
showing rows per entity far above any number of open tabs.

## Prevention

Unit tests in `service/gateway_registry/test.rs` cover the orphan verdict
(dead, forgotten, stale snapshot, pre-registry rows) and the heartbeat loop;
`service/connection/test.rs` covers pruning when one delete fails;
`service/dynamodb/tests.rs` covers the stored `gateway_id` and registry items.
A table TTL would bound rows independently and is left to an infra change.

## Prior art

- [#9726](https://github.com/macro-inc/macro/pull/9726) postmortems/2026/2026-11-05-pr9726-skip-and-retire-malformed-connection-rows-on-read.md: rows no code path owns are retired on read with a conditional delete; this reuses that shape for orphaned rows.
- [#1866](https://github.com/macro-inc/macro/pull/1866) postmortems/2026/2026-03-10-pr1866-share-single-redis-connection-per-batch.md: a send's publishes share one multiplexed connection, so per-row fan-out queues behind itself.
- [#9294](https://github.com/macro-inc/macro/pull/9294) postmortems/2026/2026-11-01-pr9294-stop-paging-on-stalled-clients-the-gateway-drops.md: an expected outcome must not be reported as a relay failure.
- Pattern: connection rows outlive what wrote them (legacy shapes, dead instances) and need retiring on read.
