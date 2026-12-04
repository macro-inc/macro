---
pr: 11569
title: "fix(search): spread one mailbox's thread reindex requests across the indexer workers"
date: 2026-11-20
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): spread one mailbox's thread reindex requests across the indexer workers

[#11569](https://github.com/macro-inc/macro/pull/11569), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

`email.threads_reindex_requested` was the one thread event sharded to the indexer's workers by mailbox rather than by thread. A mailbox that imports or resyncs publishes one request per message, so all of them ran one at a time on a single worker, and once that worker's 16-slot channel was full the poll loop waited on it: the whole partition moved at one worker's pace. In production one email partition advanced about as fast as new events arrived (catch-up about 1.06x, against 4-16x on the others) while 32% of its sampled events were reindex requests from two mailboxes, and other mailboxes' backfilled threads on it spent up to 8-11 s waiting for a 0.13 s job.

Measured on a private broker with a harness that mirrors the poll loop (ten workers, 16-slot channels, blocking handoff) and production's email processing times, on one hot partition with a deep backlog. In the first mix two mailboxes' one-thread reindex requests (1-6 per thread) make up 32% of the records, as on the production partition above; in the second one mailbox's make up 90%:

| sharding | records/s, 32% from two mailboxes (two 10-minute runs) | records/s, 90% from one mailbox (10 minutes) |
| --- | --- | --- |
| by mailbox (main) | 14.0, 13.9 | 3.7 |
| by first thread | 22.6, 22.4 | 19.3 |
| by first thread, coalescing queued rereads | 25.4, 25.0 | 46.8 |

The 14 records/s on main matches the production partition's 13.7 events/s, and 3.7 is one worker's pace. With thread sharding the partition runs at the ten workers' full rate. Coalescing commits about one in eight reindex requests without a handoff in the first mix and about half of all records in the second.

## Fix

- `email_ordering_key` shards a reindex request by its first thread id, like every other thread event. One mailbox's import spreads across the workers, and a one-thread request queues behind its thread's earlier events on the same worker instead of racing them on the mailbox's.
- `coalescible_reread_key` covers a reindex request for one thread. Handling it rereads the thread's whole current state (all its messages and properties), so while one is queued and not started, later requests for that thread are committed without a handoff, as agent-session events have been since #11189. An import publishing one request per message no longer fills its thread's worker either.
- A queued reread now absorbs only the requests directly behind it: handing off any other event for its key releases the claim. A thread's reindex requests now share a worker with that thread's other events, and some of those delete without rereading (a message whose own event flags it spam or trash). A request coalesced into a reread queued before such a delete would be lost when the delete ran after the reread. Agent-session events are all rereads, so they never release a claim this way.
- Tests: one mailbox's burst over 60 threads hands off without waiting on one worker; a thread's request lands behind that thread's backfilled event; a queued request absorbs 38 later ones for the thread; a request behind another event for its thread is handed off, not absorbed; a request for two threads neither coalesces nor claims; the ordering-key test now expects the first thread for a several-thread request. The burst, queueing, absorbing and ordering-key tests fail on main; the two others pass there and fail without the claim release.
- The delivery contract in the README and the `AGENTS.md` gotcha describe the sharding and the new coalescible event.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
