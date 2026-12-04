---
pr: 11996
title: "fix(email-focus): look up candidate senders before reading sent mail"
date: 2026-11-24
area: "email-focus"
crates:
  - "email"
paths:
  - ".sqlx/query-0914c64a0626a2810d6dc5a0760db7466c252049079ff1854ab5a4511063744f.json"
  - ".sqlx/query-678a3d2fa4a1c6addbd1b3ba9846a732bdb18312128c53c77c4c075c877a9a6b.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/focus_pg.rs"
  - "crates/email/src/outbound/focus_pg/test.rs"
severity: user-facing
source: backfilled
---

# fix(email-focus): look up candidate senders before reading sent mail

[#11996](https://github.com/macro-inc/macro/pull/11996), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Since the release that moved the recent-contact check to a set read once per page, the Focus sweep's stale-thread read got several times slower in production: its hourly p95 went from a median of about 0.57 s over the two days before to 3.7–8 s, with single calls up to 28 s against the 30 s statement timeout, and a sweep of a couple of dozen inboxes took 34–48 s.

The database's own statistics show why. The previous query cost 0.04–0.55 s and 1,000–2,500 disk reads per call; the new one costs 1.0–2.6 s and 4,800–6,300 disk reads, and its time is almost all read time. The `recent_contact` CTE reads every message the owner sent in the 90-day look-back plus their recipients, on every page, even when no thread needs the check. That mail is old and seldom read, so it is not in memory, and each message is about one page read. Locally everything was in memory, which is why the change measured as fast.

## Fix

The query now asks who the senders are before it reads any sent mail:

```
stale           candidate threads (unchanged filter, materialized)
  └─ sender     distinct senders of the threads nothing cheaper keeps
       └─ recent_contact, per sender:
            named on ≤ 200 messages → probe those messages, stop at the first
                                      the owner sent in the look-back
            named on more (a list)  → look up in sent_recipient: the owner's
                                      recipients of the look-back, read once,
                                      only when such a sender comes up
```

An inbox whose candidate senders are ordinary people never reads its sent mail at all. An inbox with list mail pays what it pays today. Each sender is checked once, not once per thread, so the per-thread list probe that made the original query time out cannot come back.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
