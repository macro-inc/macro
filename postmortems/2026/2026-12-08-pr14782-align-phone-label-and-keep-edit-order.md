---
pr: 14782
title: "fix(crm): align Phone label with first number and keep edit order"
date: 2026-12-08
area: "crm"
crates:
  - "crm_outbound"
  - "web"
paths:
  - "apps/web/src/features/crm/views/record-details-section.tsx"
  - "apps/web/tests/email-e2e/full-stack-crm.spec.ts"
  - "crates/databases/crm/outbound/src/companies_repo/contact_phones.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/contact_phones.rs"
severity: user-facing
source: written
---

# fix(crm): align Phone label with first number and keep edit order

[#14782](https://github.com/macro-inc/macro/pull/14782).

## Symptom

In a person's Record details (desktop and touch details sheet), the **Phone** label was vertically centred across the multi-line list of numbers and **Add phone**, making the first number read as part of the **Company** row above it. Editing one of a person's phone numbers also moved the edited number behind their other numbers in both the header **Call** chips and Record details.

## Root cause

1. `RecordDetailsSection` rendered **Phone** inside `SidePanel.Row`, which vertically centres its label, instead of using the top-aligned `self-start` label layout used by the multi-line **Email** and **Website** rows.
2. `CompaniesRepositoryImpl::set_contact_phones` deleted removed numbers and inserted new ones with `ON CONFLICT DO NOTHING` and `DEFAULT now()`, while every contact read sorts `crm_contact_phones` by `(created_at, phone)`. Replacing the first of two numbers deleted the old row, kept the second row's earlier `created_at`, and inserted the edited number with a newer `now()`, moving it to the end.

## Fix

1. Render the **Phone** row in `RecordDetailsSection` with the same `self-start truncate pt-1.5 text-ink-muted touch:pt-3` label and `self-start py-0.5` value wrapper as **Email** and **Website**.
2. Use `crm_contact_phones.created_at` as list position: `set_contact_phones` bases each replace on the transaction's `now()` (or the contact's existing max `created_at`, whichever is later) and stamps each number via `UNNEST($2::text[]) WITH ORDINALITY` (`base + ord * 1 microsecond`) with `ON CONFLICT (contact_id, phone) DO UPDATE SET created_at = EXCLUDED.created_at` (preserving each kept row's original `source`). `add_contact_phones` stamps appended rows after each contact's `MAX(created_at)` via a materialized `existing` CTE so rapid appends follow existing numbers in caller order.

## How it was found

Visual review of desktop and phone-width screenshots captured during dev rollout verification.

## Prevention

Added `editing_first_phone_keeps_caller_order_and_appends_follow` in `crates/databases/crm/outbound/src/companies_repo/test/contact_phones.rs` to verify in-place edit of the first number, kept `Csv` source preservation, three-number replace order, and append ordering, and extended `apps/web/tests/email-e2e/full-stack-crm.spec.ts` with desktop and 390x844 touch bounding-box alignment assertions plus desktop in-place edit order checks.

## Prior art

- [#11953](https://github.com/macro-inc/macro/pull/11953) (`postmortems/2026/2026-11-23-pr11953-order-and-lay-out-record-panels-like-other-side.md`): standardized `RecordDetailsSection` on `SidePanel.Grid` and `SidePanel.Row`, after which multi-line `Email` and `Website` rows opted into top-aligned `self-start` labels.
