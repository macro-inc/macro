---
pr: 9982
title: "fix(email): stop retrying inbox refreshes on revoked Gmail grants"
date: 2026-11-09
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - "crates/email/src/domain/mailbox/health.rs"
  - "crates/email/src/domain/mailbox/health/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/outbound/inbox_health.rs"
  - "services/email_service/src/pubsub/link_manager/process.rs"
  - "services/email_service/src/pubsub/link_manager/process/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop retrying inbox refreshes on revoked Gmail grants

[#9982](https://github.com/macro-inc/macro/pull/9982), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

The email-service refresh queue (`LinkManagerQueue`) paged as "work queue falling behind". A single Refresh message for one Gmail link had stayed in flight for hours: 0 messages visible, 1 in flight, and the oldest-message age climbing. That link's logs showed only permanent auth failures: `email provider authorization is required`, a 403 for insufficient scopes on `users.watch`, `operation is forbidden`, and needs-reauth. There were no 429s. The refresh DLQ holds about 55 messages, and the oldest is 14 days old, which is the DLQ's retention limit.

In the refresh probe (`InboxHealthService::probe` → `ProviderInboxHealth::refresh_gmail`), the 403 on `users.watch` was already logged and skipped. The failures that kept the message alive were these:

- **A 401 on the watch call was always requeued.** The watch call goes through `call_with_token` with the cached token and has no fresh-token retry. A cached token can outlive its grant. The token source therefore never saw the dead grant and never set `needs_reauth`. The probe returned an error on every delivery until the queue's retry limit (5 receives) moved the message to the DLQ. The same link was then enqueued again the next day by the hourly refresh cron.
- **Other permanent token failures were also requeued until the DLQ.** Examples are a link that no longer exists and a provider mismatch.
- **A stalled probe was held in flight with no limit.** #8410 made the worker renew visibility for as long as a message is being processed, so link purges can outlast the 300 s timeout. That applied to every message type. A probe that stalled was held in flight indefinitely instead of being redelivered. The age metric stops tracking a message after its third receive, so a 300 s-visibility queue showing an 8.4k s oldest message means some attempts were held far beyond the visibility timeout.

## Fix

```
Refresh(link)
  acquire token (cached) ── AuthRequired ─► needs_reauth stored? ─ yes ─► done
                                                                └ no ──► retry (infra failure)
  watch (cached token) ──── AuthRequired ─► watch (fresh token; token source marks needs_reauth)
                                               └ AuthRequired ─► needs_reauth stored? (as above)
                       ──── Forbidden / NotFound / Permanent ─► WARN once, keep syncing contacts
                       ──── RateLimited / Transient ─────────► error → redelivered (unchanged)
  sync contacts ─────────── store failure ─► error → redelivered (unchanged)
  whole probe capped at 240 s; a timeout is an error → redelivered toward the DLQ
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
