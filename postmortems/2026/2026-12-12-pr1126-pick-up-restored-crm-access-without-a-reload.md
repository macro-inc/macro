---
pr: 1126
title: "fix(crm): pick up restored CRM access without a reload"
date: 2026-12-12
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.test.ts"
  - "apps/web/src/features/crm/components/access-denied.tsx"
  - "apps/web/src/features/crm/views/record-access-fallback.tsx"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/docs/product/crm.mdx"
  - "docs/CRM_EMAIL_PRIVACY.md"
severity: user-facing
source: written
---

# fix(crm): pick up restored CRM access without a reload

## Symptom

An admin turned a member's CRM access off and then back on. The member's open
tabs kept showing "You don't have access to CRM", with Customers gone from the
navigation, until a reload. A tab that had not opened CRM since the revoke
also kept showing Customers until its own CRM view opened.

## Root cause

When #1088 replaced the cache-owned CRM authority with a plain query, the only
triggers that read access again were creating the CRM adapter and opening a
record. A tab showing the denial could reach neither: Customers was hidden, the
no-access view had only Back, and Back led to the same view without reading.
Nothing read on focus or visibility either: the query has refetch on window
focus off, and tabs don't share the answer.

## Fix

- The no-access view reads access again as it opens, and a record's Back and
  Escape do too.
- The view offers Try again, which reads at once.
- The access query reads again when the person returns to the window, on focus
  or when the page becomes visible.
- Every automatic read still waits until the last answer is half a minute old.
- A read stays a plain read: it changes no account and clears nothing.

## How it was found

The dev check of #1088 revoked and restored a test member's access with two tabs
open. Neither tab picked up the restore within 45 seconds, and Back to view did
not help; only a reload did.

## Prevention

- An authority unit test returns to the window across a revoke and a restore, and
  fails without the listener.
- `onRecheck` is a required prop of the no-access view, so a new call site can't
  leave it out.
- When an access check moves to a new mechanism, list every trigger that used to
  refresh it and the way back from the denied state, and test both directions.

## Prior art

- #1088 (`2026-12-11-pr1088-stop-reloading-every-tab-when-someone-loses-crm-access.md`)
  introduced the plain query. Its read triggers missed the way back from a denial.
- #837 (`2026-12-11-pr837-stop-clearing-the-cache-each-time-a-denied-members-access-is-rechecked.md`)
  showed that rechecks must be idempotent plain reads, which these stay.
- #616 (`2026-12-10-pr616-give-the-no-access-record-page-a-way-back-and-return-focus-to-share.md`)
  added Back and Escape to the no-access record page. Both keep their focus
  behavior and now read again.
- #611 (`2026-12-10-pr611-stop-offering-new-entries-to-members-without-crm-access.md`)
  gated several CRM controls on access. They read the access signal reactively,
  so they come back with it.
