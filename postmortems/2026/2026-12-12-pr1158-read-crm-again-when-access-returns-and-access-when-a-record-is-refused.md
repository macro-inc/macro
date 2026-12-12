---
pr: 1158
title: "fix(crm): read CRM again when access returns, and access when a record is refused"
date: 2026-12-12
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.test.ts"
  - "apps/web/src/features/crm/queries/access-return.ts"
  - "apps/web/src/features/crm/queries/access-return.test.ts"
  - "apps/web/src/features/crm/queries/record-refusal.ts"
  - "apps/web/src/features/crm/queries/record-refusal.test.ts"
  - "apps/web/src/features/crm/queries/dependencies.ts"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/README.md"
  - "docs/CRM_EMAIL_PRIVACY.md"
severity: user-facing
source: written
---

# fix(crm): read CRM again when access returns, and access when a record is refused

## Symptom

On dev, after #1126 let restored CRM access arrive without a reload, two gaps
remained. When access came back through Try again or Back to view, the CRM
sidebar's Pipelines section stayed empty until the member switched tabs or left
Customers. And a record opened within half a minute of a revoke showed "This
company couldn't be loaded." instead of the no-access view; its Try again read
only the record and never found out access was gone.

## Root cause

The sidebar stays mounted under the no-access view. Its pipelines query read an
empty list while the member was denied, and nothing marked it stale when access
returned: TanStack reads a stale query again only on mount, focus or reconnect.

Opening a record rechecks access only once the last answer is half a minute
old, so after a recent read the view still thought access was allowed. The
server refuses a denied member's record read with 401, the answer it also gives
for a private record, and the record view rendered its generic failure.

## Fix

The access authority tells listeners when a read moves access from denied to
allowed; the CRM invalidates its TanStack queries under `crmKeys` then, once
per query client. It also exposes an ungated access read that shares a read
under way. The company and contact query functions call it on a 401 or 403 and
fail only once it settles, so a revoke shows loading and then the no-access
view.

## How it was found

The dev check of #1126 revoked and restored a test member's access while their
CRM workspace and a record stayed open, on desktop and phone.

## Prevention

The authority tests cover the denied-to-allowed notice (including a failed read
in between and an account switch, which must not fire) and the shared ungated
read. `record-refusal.test.ts` checks that 401 and 403 ask for access, other
failures don't, and the record stays loading until access answers.
`access-return.test.ts` checks a mounted pipelines query reads again.

## Prior art

- #1126 made the access authority read again on return to the window and on
  Try again, and stopped clearing the cache on a denial; it left the reads made
  under the denial in place, which this fills.
- #13355 (in the earlier repository) is the revoke-side twin of the pipelines
  gap: `primitives/shared-pipelines.ts` reads the pipeline list again when
  access turns denied and trusts only a list with a newer read time, since a
  failed read keeps the old data. Nothing read it again on the way back to
  allowed, which the invalidation here covers.
- #574 reads a record again when a list on one of its tabs fails, sharing the
  read; the refusal read here shares an access read the same way.
- #280 added the record failure gate that showed the generic failure for a
  refused read.
