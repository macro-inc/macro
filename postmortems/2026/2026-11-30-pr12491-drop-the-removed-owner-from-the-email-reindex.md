---
pr: 12491
title: "fix(search): drop the removed owner from the email reindex actions in a consumer test"
date: 2026-11-30
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): drop the removed owner from the email reindex actions in a consumer test

[#12491](https://github.com/macro-inc/macro/pull/12491), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A Kafka consumer test added in #12063 still expected an owner on the `ReindexThread` and `ReindexThreads` email index actions, which #12088 removed (the owner now comes from the thread's link). #12088's last CI run predated #12063's merge, so the Cloud Storage test job has failed to compile on main since. This drops the field from the two expected actions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
