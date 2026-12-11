---
pr: 851
title: "fix(crm): let a teammate leave while a merge rewrites their sharing rules"
date: 2026-12-11
area: "crm"
crates:
  - "crm_outbound"
paths:
  - ".sqlx/query-7e52729bd29a112823954989414255e55adcca25725b08b1cb71b812043fd1c0.json"
  - ".sqlx/query-7f8977f487454d0031d11df02ab7153e074afb9e3f2bc374c94717f87a792e6d.json"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/merge_rules.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/member_departure.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_merge.rs"
  - "crates/databases/crm/outbound/src/record_merge.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "postmortems/2026/2026-12-11-pr851-let-a-teammate-leave-while-a-merge-rewrites-their-sharing-rules.md"
severity: user-facing
source: written
---

# fix(crm): let a teammate leave while a merge rewrites their sharing rules

[#851](https://github.com/macro-inc/macro-internal/pull/851).

## Symptom

A member leaving the team while an admin merged a company or person named in their sharing rules could deadlock with the merge. One of the two failed with `40P01`: the leave or removal errored, or the merge did.

## Root cause

A leave deletes the member's `team_user` row, locking it, and then cascades into their `crm_email_consent`. The merge locked that consent first (`rules_naming_companies` / `rules_naming_contacts`, `FOR UPDATE OF c`), then inserted the rewritten rule revision and audit rows. Their `member_user_id` foreign keys key-share-lock the same `team_user` row. Releasing a departed member's private records added a second loop through the team's previews.

## Fix

Before locking consent, the merge locks `FOR KEY SHARE`, in `user_id` order, the `team_user` rows of the members whose active rules name the merged records, as every other consent writer does. A leave now waits for the merge.

## How it was found

Code reading of the departure triggers' lock order while reviewing a related change.

## Prevention

Two race tests pause the real merge after it locks the sharer's rules, start the leave, and resume once it blocks. Both fail with `40P01` without the fix. `docs/CRM_EMAIL_PRIVACY.md` records the merge's place in the departure lock order.

## Prior art

- [#774](https://github.com/macro-inc/macro-internal/pull/774): introduced the `team_user` release trigger. Any writer that locks a member's consent must take their membership first.
- [#7479](https://github.com/macro-inc/macro/pull/7479) (`postmortems/2026/2026-10-06-pr7479-insert-contacts-in-key-order-so-concurrent-syncs.md`): lock a set of keys in a fixed order; the merge locks rule owners by `user_id`.
- The consent-withdrawal path had the same team_user/consent inversion and was fixed the same way on the multi-inbox branch (a commit there, not yet merged).
