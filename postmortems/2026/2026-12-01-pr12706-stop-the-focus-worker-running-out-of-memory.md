---
pr: 12706
title: "fix(email-focus): stop the focus worker running out of memory behind a backlog"
date: 2026-12-01
area: "email-focus"
crates:
  - "email_focus_worker"
paths:
  - "services/email_focus_worker/src/inbound/kafka_consumer.rs"
severity: user-facing
source: backfilled
---

# fix(email-focus): stop the focus worker running out of memory behind a backlog

[#12706](https://github.com/macro-inc/macro/pull/12706), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The email Focus worker runs out of memory whenever its consumer group is
behind on `macro.email`. Each restart starts against the same backlog, so
the worker is killed again within minutes. In normal operation the worker
holds about 20 MiB.

There are two reasons:

- **Per-event commits.** The consumer committed every event with
  `CommitMode::Async`. librdkafka queues one commit request per event. When
  the loop reads faster than the broker acknowledges commits, which it does
  while working through a backlog, those requests pile up, and memory grows
  with every event read.
- **Default prefetch.** With librdkafka's defaults, the consumer prefetches
  up to 100,000 records ahead of the loop, which handles them one at a time.

The worker, built from `main` and from this branch and run the same way
against a local broker with a 1,000,000-event backlog on six partitions,
gave these results. "Stalled" means the database
was paused, so every classification slot stays taken, as when classification
falls behind.

| | Before (`main`) | After (this branch) |
| --- | --- | --- |
| No backlog | 24 MiB | 18 MiB |
| Draining the backlog, peak | 360–431 MiB | 22 MiB |
| Stalled, holding | 145–152 MiB | 21–22 MiB |
| Time to drain 1,000,000 events | 58–90 s | 53 s |

With the prefetch bounded but events still committed one by one, the worker
grew to 66–197 MiB while draining. With the per-event commit also removed,
it held 22 MiB. That isolates the growth while draining to the commits. In
production, the worker reached its container limit about a minute after
starting against the backlog.

## Fix

- Commit the consumer's position on each assigned partition about once a
  second, instead of committing every event. A failed hand-off is retried on
  the next tick, and a last commit runs at shutdown. Closing the consumer
  waits for commits in flight. An event still counts as read once it is
  handed off, so a worker that dies, or loses partitions in a rebalance,
  replays at most its last second of events.
- Bound the `email-focus` group's prefetch
  (`Prefetch::Bounded { records: 100, partition_bytes: 64 KiB }`), as
  `search-processing-service` does.

No test drives the commit path: it needs a running broker. The local runs
above exercised it, and a shutdown less than a second after a burst left
nothing uncommitted.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
