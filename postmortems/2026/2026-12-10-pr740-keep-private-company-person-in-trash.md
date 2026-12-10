---
pr: 740
title: "fix(crm): keep a private company's person in the Trash while it is gone"
date: 2026-12-10
area: "crm"
crates:
  - "crm_outbound"
paths:
  - ".sqlx/query-1a0c645ccc4d212645acc5d9612963c83773eade61a5d43896795eee5b9ff8fd.json"
  - ".sqlx/query-28f53e5fd470631483101c40d72cedac4a3809887fb0445ff6540afa9f16c796.json"
  - ".sqlx/query-611505351dff7a1d0eb9b3ce37f8b9bb9a496f5eda84944ec6ee4a321841635a.json"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/mailbox_removal.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "postmortems/2026/2026-12-10-pr740-keep-private-company-person-in-trash.md"
severity: internal
source: written
---

# fix(crm): keep a private company's person in the Trash while it is gone

[#740](https://github.com/macro-inc/macro-internal/pull/740).

## Symptom

Nobody has hit this yet, because private CRM records can't be authored yet. Once they can, restoring a person from the CRM Trash after their private company has left CRM would bring them back without a company, visible to the whole team instead of only to the company's owner.

## Root cause

A person under a private company has their own Team setting and is private only through the company. The restore plan in `mailbox_removal.rs` read that privacy only from a company that was live or reachable through a merge alias. The person's removal snapshot did not record their company's visibility. So when that company was gone, the person was restored with no company and Team-visible.

## Fix

The person's removal snapshot now stores their company's visibility. If that visibility was private and the restore finds no company to file them under, the restore plan leaves them in the Trash. The plan matches the restore's own company resolution, by id and then by merge alias. This follows the existing private-record paths, which refuse or fail closed rather than fall back to a Team-visible person.

## How it was found

An independent code review of the private-records rollout.

## Prevention

`a_person_whose_private_company_is_gone_stays_in_the_trash` restores two people removed from private companies. One company is gone and its person stays in the Trash. The other is still in CRM, and its person is filed under it. On the old code the test fails: the snapshot has no company visibility, and the first person comes back without a company.

## Prior art

- [#282](https://github.com/macro-inc/macro-internal/pull/282) made restore read the live company's privacy to decide whether to take the private-records lock. It did not decide the restored person's visibility, so a person whose company was gone fell through to Team.
- [#575](https://github.com/macro-inc/macro-internal/pull/575) is the same pattern on webhooks. Every path has to check a private record, a person of a private company, and a private person.
- [#14644](https://github.com/macro-inc/macro/pull/14644) introduced CRM record visibility, with a person inheriting their company's privacy.
