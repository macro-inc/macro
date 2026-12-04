---
pr: 11178
title: "fix(search): keep three search processing tasks in production"
date: 2026-11-18
area: "search"
crates: []
paths:
  - "infra/stacks/search-processing-service/service.ts"
severity: internal
source: backfilled
---

# fix(search): keep three search processing tasks in production

[#11178](https://github.com/macro-inc/macro/pull/11178), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Holds the search processing service at three tasks in production, both as the autoscaling floor and as the desired count a deploy sets. Dev stays at one, and the production ceiling stays at ten.

The service scales on CPU, not Kafka lag, and each deploy reset it to one task. One task fell behind on the email topic for days, and the oldest unprocessed events are now close to the topic's seven-day retention. Past that point the consumer group resumes at the newest event (`INITIAL_OFFSET = Latest`), and the rest of that partition's backlog is never indexed. At three tasks every partition is catching up. A separate change removes the head-of-line block that held one task to about one worker's pace. This floor is meant to come back down once the backlog has cleared.

Merging deploys it to dev. It reaches production with the next release.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
