---
pr: 11348
title: "fix(crm): reuse manual contacts during email sync"
date: 2026-11-19
area: "crm"
crates:
  - "crm"
  - "web"
paths:
  - ".sqlx/query-4ef3ec90b468075b6b96abf173d27d15665c78ef78e608d5e33d024626a1bec0.json"
  - ".sqlx/query-8451fe9bb3f375aa4b42e85aa161777645fc513d4a16ab4ed56a18643e21ce0a.json"
  - ".sqlx/query-cf6645e0edea4a6a686739e9be38a0a915b2ea4da77b9d31f5ac789cdb466a77.json"
  - "apps/web/tests/email-e2e/full-stack-crm.spec.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/test/contact_emails.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): reuse manual contacts during email sync

[#11348](https://github.com/macro-inc/macro/pull/11348), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Sending from a manual unfiled contact can leave the team with two contacts
for the same work address. Mail sync looks up its contact by domain company
and primary address, which misses the unfiled record. The persisted-state
regression found two contacts on the baseline. It passed on the fix
(0/1 at `cd22f69f4ad`, 1/1 at `f62d997a326`). All 14 CRM
contact-address tests passed on the fix.

Both hosted baseline provider cases failed at the persisted record comparison,
including their retries. Both fixed cases passed on the first attempt, and
all 71 gating scenarios passed. The separate coverage check reported four
existing stale network rows. The per-test browser stack independently went
from 0/2 to 2/2 with the fixed worker.
[Hosted baseline](https://github.com/macro-inc/macro/actions/runs/44384060533/attempts/2)
[Hosted fix](https://github.com/macro-inc/macro/actions/runs/44387830178)

The local repeat used two Chromium workers, 24 runs per provider, and no
retries. On the `616f3d087b1` baseline rerun, **0/48 passed**. Every attempt
found the duplicate at the persisted record assertion. With the
`f62d997a326` publish worker and the same bundle, **48/48 passed**. The
first baseline batch reproduced the duplicate in 30 attempts, with 18
stopping earlier during a runner slowdown.

## Fix

- Refresh the existing contact when it is the sole manual unfiled holder and
  that work address is its primary address. Keep its ID and Company and
  record the contributing mailbox on that contact.
- Keep domain company creation and updates independent. The domain company
  still receives the interaction even when the contact stays unfiled.
- Extend the contact's New email scenario to assert the original ID and
  Company and exactly one team contact holding the address in persisted state
  after CRM population.

A manual contact filed under a different company with the same primary
address still gets a second contact under the domain company.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/full-stack-crm.spec.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`

## Prior art

_not recorded_
