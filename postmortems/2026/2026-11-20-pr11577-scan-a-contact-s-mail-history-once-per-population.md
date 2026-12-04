---
pr: 11577
title: "fix(crm): scan a contact's mail history once per population"
date: 2026-11-20
area: "crm"
crates:
  - "crm"
paths:
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/thread_exclusions.rs"
  - "crates/crm/src/outbound/companies_repo/test/population_scans.rs"
severity: user-facing
source: backfilled
---

# fix(crm): scan a contact's mail history once per population

[#11577](https://github.com/macro-inc/macro/pull/11577), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

When a large team's CRM population ran against a mailbox in the middle of a
backfill, the CRM eligibility check hit its 15-second statement cap over and
over, and that team's contacts stopped filling in. All the timeouts came from
one large mailbox, and all of them were in `may_contribute_contact`, the
precheck in `CrmServiceImpl::populate_contact`. None were in the population
transaction.

Email sync queues one population job per message and address, so a busy
correspondent gets a job for every message. Each job ran the full
address-history scan (`interactions.sql`) as its precheck. Only then did it reach
`populate_changes_nothing`, which skips a job whose message the stored contact
already covers, and most jobs stop there. A job that did write then ran the same
scan a second time inside its transaction. The scan's cost follows the address's
whole history in the mailbox: on a 443k-message mailbox seeded locally, the
heaviest correspondent's scan read 726k buffers (1.0 s warm, 65k block reads
cold).

## Fix

```
before: admission + full scan  -> generic/own-domain checks -> no-op check -> tx: full scan -> write
after:  admission              -> generic/own-domain checks -> no-op check -> tx: full scan -> write
```

The precheck keeps its documented job: admission before metadata enrichment or
ingestion, meaning a live primary mailbox, membership, consent and the domain
block. It no longer reads message history. The history scan runs once, inside
the population transaction, after the checks that can skip the job.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
