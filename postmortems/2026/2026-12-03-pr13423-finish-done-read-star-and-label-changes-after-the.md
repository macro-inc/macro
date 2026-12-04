---
pr: 13423
title: "fix(email): finish Done, read, star and label changes after the request is dropped"
date: 2026-12-03
area: "email"
crates:
  - "graphql_email"
paths:
  - "crates/graphql_email/AGENTS.md"
  - "crates/graphql_email/src/mutation.rs"
  - "crates/graphql_email/src/mutation/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): finish Done, read, star and label changes after the request is dropped

[#13423](https://github.com/macro-inc/macro/pull/13423), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`setEmailThreadArchived`, `setEmailThreadsArchived`, `markEmailThreadSeen`, `markEmailThreadUnread`, `setEmailThreadState` (read, star, Trash, Spam) and `updateEmailThreadLabel` now run their service write through `run_on_own_task`. The folder writes and the draft delete already use that helper, and this follows them. Once DSS has the request, a dropped connection can't cancel the write.

- Error mapping, logs and the thread reload after the write are unchanged.
- The spawned task carries the request's span and agent correlation context, through the helper.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
