---
pr: 11447
title: "fix(search): keep queue messages hidden while they run and hand them back on a stop"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/main.rs"
  - "services/search_processing_service/src/process.rs"
  - "services/search_processing_service/src/process/worker.rs"
  - "services/search_processing_service/src/process/worker/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): keep queue messages hidden while they run and hand them back on a stop

[#11447](https://github.com/macro-inc/macro/pull/11447), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

The search event queue workers neither renewed a message's visibility nor took part in a graceful stop. The queue hides a received message for 120 s, so work that ran longer could be delivered again and run beside itself, and a deploy or scale-in killed a task with messages in hand, which came back only after their visibility lapsed.

## Fix

- `process/worker.rs` `supervise`: each message runs beside a heartbeat that hides it again every 30 s for 120 s, up to the five-minute processing limit, after which it is abandoned and returns once its last extension lapses. The heartbeat is its own future, so a stalled visibility change holds up neither the work nor the stop, and it sends nothing once the stop arrives, so no extension lands after a hand-back. Each visibility change is bounded to 3 s, since the queue client has no timeout of its own.
- On a stop the workers take no more messages (the admission wait and the idle and error back-offs yield to it), hand back together any messages received as the stop arrives (a receive still unanswered 4 s after the stop is given up on), give the messages in progress 5 s, then hand those back with visibility 0, so another task picks them up without waiting out the timeout. Each round span records how many it handed back or abandoned.
- `main` waits for the workers beside the Kafka consumer, inside the task's 10 s stop timeout.
- The one-off 300 s extension replays had (#11389) is replaced by the heartbeat, which every message now gets.
- README "Search event queue workers".

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
