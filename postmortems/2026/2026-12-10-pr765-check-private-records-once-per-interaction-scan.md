---
pr: 765
title: "fix(crm): check private records once per interaction scan"
date: 2026-12-10
area: "crm"
crates:
  - "crm_outbound"
paths:
  - ".sqlx/query-4e2bf9c29bc41706131c4929d75aaf58945c7bb6c6bc835d45d8b9e370f80271.json"
  - ".sqlx/query-7a5c9f7f0dee8c659822a986e42a3cb281452a07fe4e29d23f54732798fee934.json"
  - "crates/databases/crm/outbound/src/companies_repo/email_privacy/interactions.sql"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_privacy/interaction_parity.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_privacy/interaction_parity/cap_fallbacks.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_privacy/interaction_parity/private_records.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "postmortems/2026/2026-12-10-pr765-check-private-records-once-per-interaction-scan.md"
severity: internal
source: written
---

# fix(crm): check private records once per interaction scan

[#765](https://github.com/macro-inc/macro-internal/pull/765).

## Symptom

Nobody has hit this yet, because private CRM records can't be authored yet. On a benchmark mailbox, the interaction scan behind CRM email updates timed out in two cases: when every candidate thread had a private co-participant, and when the target address itself was private on a busy mailbox. Once private records can be authored, email updates for busy mailboxes in a team with private records would stop.

## Root cause

`interactions.sql` applied the private-record veto inside its shared per-thread predicate by calling `crm_email_thread_private($1, thread_id)`. That function calls `crm_email_address_private` once per participant. PostgreSQL doesn't inline either function in that position, so each call is planned again ("SQL function ... during startup") and costs roughly 40 buffer reads on top of the plan. On a history of 90k candidate threads that is far past the scan's 15 s budget. A private target paid the same cost on every thread, although the answer comes from the target's own address and is the same for every thread.

## Fix

The scan now resolves the team's private contacts (private contacts plus the contacts of private companies) and private-company domains once, in materialized CTEs. For each candidate thread it reads the thread's participants, drafts included, and probes `crm_contact_emails_team_address_idx` once per address. It then checks the domain and its dot-suffixes against the private domains. This mirrors the two functions exactly. A private target is decided once in `mailbox_state` and withholds every thread before any history is read, like the existing `self_blocked` short-circuit. The privacy check now costs a few index probes per thread instead of a function plan per thread.

## How it was found

Benchmarking the previous pass on this scan (#283). The every-thread-private case timed out before and after that change, and the profile showed the time in the per-thread function calls.

## Prevention

`interaction_parity/private_records.rs` pins two plans. In the first, a private target reads no mail history rows. In the second, no plan node calls a privacy function more than once, with a few private contacts and with more than 1000. Both tests fail against the previous query. The existing interaction parity tests still compare the scan's results with the SQL functions.

## Prior art

- [macro#10265](https://github.com/macro-inc/macro/pull/10265) made `crm_email_domain_blocked` and the exclusion rules set-based in the same scan. That is the same move for the block rules, and it added the parity tests.
- `postmortems/2026/2026-11-20-pr11577-scan-a-contact-s-mail-history-once-per-population.md`: the same 15 s timeout came from repeating expensive per-call work. Compute it once.
- [#283](https://github.com/macro-inc/macro-internal/pull/283) bounded the scan's stages with covering indexes. It is the baseline this change was measured against.
