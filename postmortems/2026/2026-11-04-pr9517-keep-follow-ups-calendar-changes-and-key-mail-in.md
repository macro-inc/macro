---
pr: 9517
title: "fix(email): keep follow-ups, calendar changes and key mail in Focus"
date: 2026-11-04
area: "email"
crates:
  - "complete_graph"
  - "email"
  - "email_focus_worker"
  - "graphql_email"
  - "macro_db_client"
paths:
  - ".sqlx/query-07fb7795589565482a7a5637f3a6bc7abecd4b6e5caf4bf48088db8c276a87e3.json"
  - ".sqlx/query-0b75f58158446630c709f49d5c06165a33d78f048daaf4b5d51e50d0c5b1258f.json"
  - ".sqlx/query-4ea7cf38da5f6527f03cb85e1aea923bffb49d9e90eedf1d7014cb11f2cdfe5b.json"
  - ".sqlx/query-5d67f3eb1f40039f8c892b01dfcdf48969c3943748d447b14b5ac1e497a1d1a9.json"
  - ".sqlx/query-65114771d7f78f812488196eba0b96b325ac8c8fe9eafb3bba2c58a0f75c2917.json"
  - ".sqlx/query-6ae01ede4239a6d05e70b1efd6d912e1ed14a6c575267ad6607bfe654eb3cc20.json"
  - ".sqlx/query-862dc37caafc34b0e704a54a782f2d6d4b949f78a45d3c0bda01c63e1842f5c1.json"
  - ".sqlx/query-86bb7ac593a43d6168db00f97999c5168b76ba4ca71b729921f9c425298d91aa.json"
  - ".sqlx/query-95f7a63d62734055e597dc81a3dd64d7ad41a7b379086980a533f2ff5e5302b7.json"
  - ".sqlx/query-a9de89d42ce460860138106dd395aa23a5d2fc1e187a3ea149e0c9c06d9294ad.json"
  - ".sqlx/query-cd9fbd473a524bea0be21c40dc68018d0552b556a93e9c5e8a6a8d1d4a3d9fec.json"
  - ".sqlx/query-e0fb2c92ab5c17b3b872c396babd02295055a9eb318fa968a4db79ba6807d381.json"
  - "crates/complete_graph/src/schema.rs"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_focus_waiting.sql"
  - "crates/email/src/domain/focus.rs"
  - "crates/email/src/domain/focus/calendar.rs"
  - "crates/email/src/domain/focus/calendar/test.rs"
  - "crates/email/src/domain/focus/input.rs"
  - "crates/email/src/domain/focus/input/test.rs"
  - "crates/email/src/domain/focus/models.rs"
  - "crates/email/src/domain/focus/ports.rs"
  - "crates/email/src/domain/focus/rule.rs"
  - "crates/email/src/domain/focus/rule/experiment.csv"
  - "crates/email/src/domain/focus/rule/test.rs"
  - "crates/email/src/domain/focus/service.rs"
  - "crates/email/src/domain/focus/service/test.rs"
  - "crates/email/src/domain/focus/signals.rs"
  - "crates/email/src/domain/focus/signals/test.rs"
  - "crates/email/src/outbound/focus_pg.rs"
  - "crates/email/src/outbound/focus_pg/test.rs"
  - "crates/graphql_email/src/focus.rs"
  - "crates/macro_db_client/migrations/20261104031220_email_thread_focus_read_time_columns.sql"
  - "crates/macro_db_client/migrations/20261104031221_email_thread_focus_read_time_index.sql"
  - "docs/agent-guide/email.md"
  - "services/email_focus_worker/src/inbound/sweep.rs"
  - "services/email_focus_worker/src/main.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(email): keep follow-ups, calendar changes and key mail in Focus

[#9517](https://github.com/macro-inc/macro/pull/9517), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Focus left out threads it should show, and mislabeled others:

- "Follow up" appeared on threads where someone else wrote last.
- Threads the owner answered last dropped out, because Focus filters on signal and nothing reclassifies a thread as it ages.
- A rescheduled meeting never appeared.
- Mail waiting on the owner's reply, and mail from people they had just written to, could fall out on a low score, and those threads read as very low importance when they did stay.

**Why the reschedule was missing.** `decide` vetoed calendar mail by design: any thread whose first subject carried a calendar prefix, or that Jev scored at least 0.7 on its one calendar question, was forced out whatever else it read as. That question covers invites, updates and RSVPs alike, so an update could not be told from noise. Separately, `is_signal` gated classification and the list, so a notice Gmail filed under Updates was never classified at all. The subject check also read only the first message and had no reschedule form.

## Fix

```
  mail ─▶ worker: signals + Jev answers ─▶ decide ─▶ email_thread_focus
                                                     is_focus, pinned, awaiting_reply,
                                                     calendar_hold_until, labels,
                                                     importance, rule_version
                                                              │
  user.emailFocus ◀─ applied at read: the 3-day wait, the     │
                     event's end, and who wrote last ◀────────┘
```

`decide` stays pure and time-free. Everything that depends on the clock lives in the query, so a thread joins Focus when it has waited long enough, and leaves when its event is over, without being reclassified.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
