---
pr: 10684
title: "fix(email): keep retrying Outlook mail through a provider outage"
date: 2026-11-13
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: backfilled
---

# fix(email): keep retrying Outlook mail through a provider outage

[#10684](https://github.com/macro-inc/macro/pull/10684), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

An Outlook message whose reconciliation failed 50 times was abandoned, whatever the cause (#10107). The limit exists for messages that can never succeed. During a long Microsoft Graph outage, every queued message fails with a 5xx or a timeout. After about a day of backoff they would all be abandoned, and would wait for their next change at Microsoft, a resync or a reconnect before being retried. A multi-hour Exchange Online incident is under way now, and rows queued at its start are getting close to that limit.

## Fix

```
reconcile fails ──► message_retry(error, attempts)
  RateLimited / CredentialsUnavailable / AuthRequired ─► own delay, claim given back             (unchanged)
  Permanent / Forbidden ───────────────────────────────► 600 s; abandoned on the 3rd claim         (unchanged)
  Transient (Graph 5xx or 408, request never answered) ─► 30 s doubling to 30 min; never abandoned (new)
                                                          claim given back once the delay is 30 min
  anything else ───────────────────────────────────────► 30 s doubling to 30 min; abandoned on the 50th claim (unchanged)
```

Once the backoff reaches its longest delay, a transient failure gives its claim back, the way throttling already does. `attempts` then stays at 6, so the row keeps waiting 30 minutes between tries and never moves toward the limit.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
