---
pr: 14217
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
  - "services/connection_gateway_service/src/api/connection.rs"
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
  - "services/connection_gateway_service/src/service/orphan_pruner.rs"
  - "services/connection_gateway_service/src/service/orphan_pruner/test.rs"
  - "services/connection_gateway_service/src/service/sender.rs"
severity: user-facing
source: written
---

# fix(connection_gateway): skip and retire connection rows a dead instance left behind

[#14217](https://github.com/macro-inc/macro/pull/14217), not merged yet.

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
(`service/gateway_registry.rs`). Each instance watches the registry across
its own reads and calls a peer dead once it has gone five minutes of its own
monotonic time without seeing a new heartbeat from it, so no wall clock, a
fast one included, can make a live peer read as dead. A missing entry is
weaker evidence than a stopped heartbeat: absence counts only across reads
at most 50 seconds apart with none failing between them, from the read that
finds the entry missing and again from the first read after a gap or a
failed read. An instance watches at most 8,192 peers, and at the bound
registry entries take the places of dead peers gone from it, the longest
gone first. A send skips rows of a dead instance and queues some of them,
within a per-send bound and while a bounded queue has room, for one
background pruner (`service/orphan_pruner.rs`) that re-judges each when its
turn comes and deletes it only if its owner, `created_at` and `last_ping`
are unchanged. A row is pruned only after a send to its entity finds it, so
an entity that gets no more sends keeps its orphaned rows. Nothing is judged
from a read over two minutes old or for a row written or pinged around the
read. A row naming no instance, from before this change, is never judged:
nothing says its writer stopped, so the rows already left need a one-off
delete once no task of the old version runs, selecting only rows with no
`gateway_id` and deleting each on that condition. The first check to find an
instance's own heartbeat unrecorded for half the dead threshold expires its
lease for good: it refuses new sockets, and its next heartbeat round,
normally well within the other half of the threshold, drops its open ones
and exits. A heartbeat only renews an entry that still exists: one refused
because its entry was deleted exits the same way at once. So peers counting
the entry's absence never judge a running instance dead while it serves. A
task suspended for longer than the dead threshold is the exception: it
serves until its first heartbeat round after it resumes, or on, if both its
clocks show under half the threshold since its last heartbeat and no renewal
finds its entry deleted. Every registry call, and the background orphan and
exit-sweep deletes, has a timeout; closing a socket and retiring a malformed
row on read do not. Relay failures log once per send.

## How it was found

Log volume in Datadog, then a read-only scan of the dev connection table
showing rows per entity far above any number of open tabs.

## Prevention

`service/gateway_registry/test.rs` covers the verdict (dead only after
watching a peer's heartbeat stop, whatever the clocks say; deleted, unknown
and unreadable registry items, including after failed reads and read gaps;
the observation bound and what takes a place at it; stale reads; rows
written or pinged around a read; rows naming no instance) and the heartbeat
against a fake registry and manager (startup, forgetting, the lease latch,
exit on a lapse, a pause, a late acknowledgement, a clock step or a deleted
entry, hung calls, cadence, sockets admitted while the exit sweeps).
`service/orphan_pruner/test.rs` covers re-judging mid-batch, shutdown,
dedupe, a scan whose start is drawn per send, superseded, failed and hung
deletes and the queue. `service/connection/test.rs` covers partitioning a
send's rows (not a whole send through Redis) and dropping every socket.
`service/dynamodb/tests.rs` builds the delete request and checks its
condition (a row read without a ping matches one stored with a null ping),
the stored `gateway_id`, the renewal's condition on its entry existing, and
registry items, never read as connection rows; it runs renewals against a
stub endpoint answering as DynamoDB does, so a refused condition reads as a
deleted entry and other refusals as errors. A local run against LocalStack
executed the deletes and an instance exiting after its entry was deleted. A
table TTL is left as a follow-up: it is not only an infra change, since rows
carry no expiry attribute, so the service would have to write and refresh
one (idle sockets included), rows already stored would need a backfill, and
DynamoDB removes expired items with no hard deadline.

## Prior art

- [#9726](https://github.com/macro-inc/macro/pull/9726) postmortems/2026/2026-11-05-pr9726-skip-and-retire-malformed-connection-rows-on-read.md: rows no code path owns are retired on read with a conditional delete; this reuses that shape for orphaned rows.
- [#1866](https://github.com/macro-inc/macro/pull/1866) postmortems/2026/2026-03-10-pr1866-share-single-redis-connection-per-batch.md: a send's publishes share one multiplexed connection, so per-row fan-out queues behind itself.
- [#9294](https://github.com/macro-inc/macro/pull/9294) postmortems/2026/2026-11-01-pr9294-stop-paging-on-stalled-clients-the-gateway-drops.md: an expected outcome must not be reported as a relay failure.
- Pattern: connection rows outlive what wrote them (legacy shapes, dead instances) and need retiring on read.
