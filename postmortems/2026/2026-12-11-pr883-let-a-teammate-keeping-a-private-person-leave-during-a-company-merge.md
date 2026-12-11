---
pr: 883
title: "fix(crm): let a teammate keeping a private person leave during a company merge"
date: 2026-12-11
area: "crm"
crates:
  - "crm_outbound"
paths:
  - ".sqlx/query-06eb5e5ffc6cea3ffd40ee541040058181b4a2bace9632b373e897a5f39c902b.json"
  - ".sqlx/query-b4f4c25b4243c60a3b40c3e991ae18b392401a522ba8257768d4b04abcc65ac8.json"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/merge_rules.rs"
  - "crates/databases/crm/outbound/src/companies_repo/merge.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_merge.rs"
  - "crates/databases/crm/outbound/src/record_merge.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "postmortems/2026/2026-12-11-pr883-let-a-teammate-keeping-a-private-person-leave-during-a-company-merge.md"
severity: user-facing
source: written
---

# fix(crm): let a teammate keeping a private person leave during a company merge

[#883](https://github.com/macro-inc/macro-internal/pull/883).

## Symptom

A teammate leaving or removed from the team while an admin merged a company could deadlock with the merge (`40P01`), so either the leave or the merge failed. It needed a private person of theirs filed under a company being merged, and their sharing rules, or a shared inbox's rules that they delegate, naming the merged records.

## Root cause

`lock_company_merge` locked the companies and every person filed under them, and only later (`rules_naming_companies`/`rules_naming_contacts`) the rule owners' `team_user` rows and the rules' consents. A departure locks the member's `team_user` row, the consents of the shared inboxes they delegate (`team_user_05`), then their private companies and people (`team_user_release_private_crm_records`). The merge held the private person and waited for the membership or consent; the departure held those and waited for the person.

## Fix

The merge takes the rule owners' `team_user` rows (`FOR KEY SHARE`) and the rules' consents (`FOR UPDATE`), for rules naming the merged-away companies or anyone filed under the merged companies, before any company or person. Its exclusive privacy lock keeps that rule set fixed until commit.

## How it was found

Code reading of the departure triggers' lock order during the multi-inbox review; #851's fix left the record locks ahead of the rule locks.

## Prevention

Two race tests pause the real merge just after its record locks (a test-only gate), start the departure, and resume once it blocks: one for the member's own rules, one for a promoted shared inbox they delegate. Both fail with `40P01` without the fix. `docs/CRM_EMAIL_PRIVACY.md` gives the merge's full place in the departure lock order.

## Prior art

- [#851](https://github.com/macro-inc/macro-internal/pull/851) (`postmortems/2026/2026-12-11-pr851-let-a-teammate-leave-while-a-merge-rewrites-their-sharing-rules.md`): the same merge-versus-leave deadlock through the member's consent; it moved the `team_user` lock ahead of the consent, but not ahead of the records.
- [#774](https://github.com/macro-inc/macro-internal/pull/774): the release trigger locks a departing member's private records after their membership, so any writer touching those records takes memberships and consents first.
- [#7479](https://github.com/macro-inc/macro/pull/7479) (`postmortems/2026/2026-10-06-pr7479-insert-contacts-in-key-order-so-concurrent-syncs.md`): lock a set of keys in a fixed order; memberships go in `user_id` order, consents in `link_id` order.
