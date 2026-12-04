---
pr: 11820
title: "fix(email-focus): read recent contacts once and sweep past a failing inbox"
date: 2026-11-23
area: "email-focus"
crates:
  - "email"
  - "email_focus_worker"
paths:
  - ".sqlx/query-1a469498d60cc8ea0eb40f8b05ef424d6106c544217e851430df43ea2f45cdf8.json"
  - ".sqlx/query-678a3d2fa4a1c6addbd1b3ba9846a732bdb18312128c53c77c4c075c877a9a6b.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/focus/service.rs"
  - "crates/email/src/domain/focus/service/test.rs"
  - "crates/email/src/outbound/focus_pg.rs"
  - "crates/email/src/outbound/focus_pg/test.rs"
  - "docs/runbooks/email-focus.md"
  - "services/email_focus_worker/src/inbound/sweep.rs"
  - "services/email_focus_worker/src/metrics.rs"
severity: user-facing
source: backfilled
---

# fix(email-focus): read recent contacts once and sweep past a failing inbox

[#11820](https://github.com/macro-inc/macro/pull/11820), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

The Focus sweep reads each inbox's stale threads with `stale_threads`. Its p95 was 1.0–3.6 s against a 500 ms target, and on a large inbox the first page of the 30-day window ran past the query's 30 s `statement_timeout` (SQLSTATE 57014), which failed the sweep. Because the sweep returned on the first inbox that failed, every inbox after that one went unswept that hour too. At the measured sweep pace (up to 41 s for 30 inboxes) a sweep of 2,000 inboxes would also outgrow its 30 min interval.

The cost was the recent-contact check. For every thread in the window it joined the thread's sender through `email_message_recipients.contact_id` to every message ever addressed to that contact, then filtered those to the owner's recent sent mail. A mailing list is both the sender and a recipient of all mail through it, so every list thread probed the list's whole history: on a production-shaped inbox, 3,478 threads × ~6,700 recipient rows = 33M primary-key probes.

## Fix

```
before: for each thread in the window
          for each inbound message
            for each message ever addressed to its sender   <- whole list history
              is it the owner's recent sent mail?

after:  recent_contact = contacts on the owner's sent mail in the look-back  (once)
        for each thread in the window
          is any inbound sender in recent_contact?                           (hash lookup)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
