---
pr: 9290
title: "fix(crm): stop mailbox backfills from queueing on one CRM domain lock"
date: 2026-11-01
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-1443d3a29f699b4ef3cf30c9591aa26ce5dc85b6603605b4eaa8d532d0cfff82.json"
  - "crates/crm/src/outbound/companies_repo.rs"
severity: user-facing
source: backfilled
---

# fix(crm): stop mailbox backfills from queueing on one CRM domain lock

[#9290](https://github.com/macro-inc/macro/pull/9290), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

When a new mailbox connects, its backfill queues a CRM populate job for every message participant. Most of those jobs repeat a contact the CRM already has, but each one still took the per-(team, domain) advisory lock and ran five or six statements while holding it. When many jobs land on one domain, every backfill worker lines up on that single lock.

In production this put over 100 sessions in a queue on one lock key, each waiting about 1.5 s. 98% of primary DB time was advisory-lock waits, with CPU at 6%. The "connections blocked on locks" and "load above vCPU count" monitors fired repeatedly. The shared email backfill queue grew to 20k messages, which stalled every user's backfill. In 30 minutes, one mailbox produced 3.5k sampled populate spans for only 56 distinct senders.

## Fix

```
populate_contact
  ├─ lock-free check: would this change anything? ──yes──┐
  │                                                      │
  │  no → return (nothing to write)                      ▼
  └──────────────────────────────── take (team, domain) lock → existing upsert
```

The check is one query, and it reports "nothing would change" in two cases:

- **Received mail, no company:** received mail for a domain with no company. Received mail never creates a company.
- **Already covered:** the company, contact and this mailbox's source row already cover the interaction. That means no newer `last_interaction`, no earlier `first_interaction` for sent mail, and no missing name to fill.

Anything else takes the lock exactly as before. Skipping is equivalent to the locked populate running at the moment of the check, because it writes nothing.

The check takes `FOR KEY SHARE` on the source row. If a depopulate is deleting that row, the check waits for it to commit, sees the row gone, and takes the locked path, which recreates the contact. Concurrent upserts take a no-key update lock, which doesn't conflict with key share, so the check adds no new serialization.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
