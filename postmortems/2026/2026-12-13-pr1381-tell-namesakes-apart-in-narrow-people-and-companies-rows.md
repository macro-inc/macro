---
pr: 1381
title: "fix(crm): tell namesakes apart in narrow People and Companies rows"
date: 2026-12-13
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/core/company.test.ts"
  - "apps/web/src/features/crm/core/company.ts"
  - "apps/web/src/features/crm/core/contact.test.ts"
  - "apps/web/src/features/crm/core/contact.ts"
  - "apps/web/src/features/crm/views/company-row.tsx"
  - "apps/web/src/features/crm/views/contact-row.tsx"
  - "apps/web/src/features/crm/views/record-row.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-13-pr1381-tell-namesakes-apart-in-narrow-people-and-companies-rows.md"
severity: user-facing
source: written
---

# fix(crm): tell namesakes apart in narrow People and Companies rows

[#1381](https://github.com/macro-inc/macro-internal/pull/1381).

## Symptom

On a phone, two people with the same name at different companies looked
identical in **People**: each row showed only the name and the date. Companies
with the same name at different domains looked the same in **Companies** too,
apart from a logo when one resolved.

## Root cause

The wide CRM rows have their own column layouts with email, role, company or
domain, but a narrow list (a phone, or a narrow pane) swaps them for the shared
narrow row, which carries an icon, the title and a date for every entity type.
Nothing put the CRM detail back.

## Fix

`CrmListRow` takes a `narrowDetail` line and renders it under the shared
narrow row, lined up with the name. A person's line is their company, else an
email the name doesn't already show; a company's is its primary domain unless
the name is that domain. A row with nothing to add stays one line. The shared
narrow row is unchanged.

## How it was found

A dev walk of the people merge at phone width.

## Prevention

Unit tests pin which line each record gets, including the cases that would
repeat the title: a person titled by their address, a company named by that
address's domain, a company named by its own domain. The line's placement
follows the name's bottom edge at any text size and was checked in a browser
at phone width, at a larger text size and in a narrow desktop pane.

## Prior art

- #13323 and #13289 tell same-named CRM records apart by email or company; the
  narrow row uses the same detail.
- #13616 and #13710 added an address to channel rows but only in some row
  branches; here the line sits in the one narrow branch every CRM list renders.
- #13510 changed the shared narrow row for calendar search rows; this keeps the
  change in CRM code instead.
