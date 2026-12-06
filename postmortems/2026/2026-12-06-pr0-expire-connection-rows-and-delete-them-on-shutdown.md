---
pr: 0
title: "fix(connection_gateway): expire connection rows and delete them on shutdown"
date: 2026-12-06
area: "connection_gateway"
crates:
  - "connection_gateway"
paths:
  - "infra/stacks/connection-gateway/connection_table.ts"
  - "services/agent_harness_service/src/cognition/api/context/test.rs"
  - "services/connection_gateway_service/AGENTS.md"
  - "services/connection_gateway_service/src/api/connection.rs"
  - "services/connection_gateway_service/src/api/connection/messages.rs"
  - "services/connection_gateway_service/src/constants.rs"
  - "services/connection_gateway_service/src/main.rs"
  - "services/connection_gateway_service/src/service/connection.rs"
  - "services/connection_gateway_service/src/service/connection/test.rs"
  - "services/connection_gateway_service/src/service/dynamodb.rs"
  - "services/connection_gateway_service/src/service/dynamodb/tests.rs"
  - "services/connection_gateway_service/src/service/sender.rs"
  - "services/connection_gateway_service/src/service/sender/test.rs"
severity: internal
source: written
---

# fix(connection_gateway): expire connection rows and delete them on shutdown

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

The gateway logged `failed to publish message to redis` about 183 million
times in a week in dev (thousands in prod). Sends to some entities fanned out
to well over a thousand connection rows, most of them for sockets that no
longer existed.

## Root cause

Connection rows in DynamoDB had no TTL and were deleted only when the
instance holding the socket saw it close. The server had no graceful
shutdown, so every deploy (dozens a day in dev) stopped instances without
closing their sockets and left all their rows behind. Each send published
once per row over one shared Redis connection, the publishes timed out, and
`sender.rs` logged an error for every row.

## Fix

Rows carry an `expires_at` attribute that the table's DynamoDB TTL deletes
by. Writes and pings stamp it two hours ahead, an open socket refreshes its
rows on its first frame every ten minutes, and reads skip expired rows,
because TTL deletion is lazy. Rows without it are still read, so a rolling
deploy drops no live socket. On SIGTERM the server stops accepting, each
socket handler closes its socket and deletes its rows as on a client close,
and the instance waits for that up to six seconds. A send logs failed
publishes once, with the failed count and the first error.

## How it was found

Log volume alerts on the dev log pipeline, traced to the per-row error line
and the row counts per entity in the connection table.

## Prevention

Unit tests cover the `expires_at` stamp and refresh arithmetic, reads
skipping expired rows while keeping unstamped ones, the refresh pacing, the
shutdown drain deleting every socket's rows and giving up after its timeout,
and the once-per-send failure count.

## Prior art

- [#9726](https://github.com/macro-inc/macro/pull/9726) postmortems/2026/2026-11-05-pr9726-skip-and-retire-malformed-connection-rows-on-read.md: reads must survive a bad row; this fix keeps that and adds expiry to the same read path.
- [#1866](https://github.com/macro-inc/macro/pull/1866) postmortems/2026/2026-03-10-pr1866-share-single-redis-connection-per-batch.md: sends share one multiplexed Redis connection, which is why a thousand dead rows queue behind each other and time out together.
- [#14217](https://github.com/macro-inc/macro/pull/14217) (closed unmerged): an instance registry with heartbeats, fencing, and a pruner; replaced by this TTL and shutdown cleanup as the smaller fix.
