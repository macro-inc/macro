---
pr: 4650
title: "fix(soup): reduce date-group header padding"
date: 2026-07-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/section-header.tsx"
severity: user-facing
source: enriched
---

# fix(soup): reduce date-group header padding

[#4650](https://github.com/macro-inc/macro/pull/4650), merged 2026-07-10.

## Symptom

Date dividers in the inbox and section headers in tasks and CRM looked taller than the surrounding rows.

## Root cause

`SoupSectionHeader` applied `py-2` vertical padding in `section-header.tsx`.

## Fix

Reduce the shared header's padding to `py-1.5`. This tightens the same row type in each view.

## How it was found

An internal visual report called out the excess header padding.

## Prevention

No new regression test added.

## Prior art

None found.
