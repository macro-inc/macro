---
pr: 11264
title: "fix(notifications): list pull request and agent session mentions under Mentions"
date: 2026-11-18
area: "notifications"
crates:
  - "notification_inbox"
paths:
  - "crates/notification_inbox/AGENTS.md"
  - "crates/notification_inbox/src/domain/models.rs"
  - "crates/notification_inbox/src/domain/rows.rs"
  - "crates/notification_inbox/src/domain/rows/test.rs"
  - "crates/notification_inbox/src/domain/service/test.rs"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): list pull request and agent session mentions under Mentions

[#11264](https://github.com/macro-inc/macro/pull/11264), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A mention of you in a GitHub pull request or in a prompt to an agent session was listed only under Pull requests or Agents, so the Mentions filter hid it and a clear of mentions left it. Such a row is now also listed as a discussion mention, the kind for mentions outside a channel (as comment mentions are), through the same `also_listed_as` rule as #11232; row types and how rows look are unchanged, and the web already matches clears on `alsoListedAs` (#11242), so it needs no change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
