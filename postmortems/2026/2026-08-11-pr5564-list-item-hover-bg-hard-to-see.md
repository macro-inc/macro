---
pr: 5564
title: "fix(soup): list item hover bg hard to see"
date: 2026-08-11
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/composed/ListEntity.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/companies/CompanyListEntity.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/InboxCard.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/TaskListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(soup): list item hover bg hard to see

[#5564](https://github.com/macro-inc/macro/pull/5564), merged 2026-08-11.

## Symptom

Hovered and keyboard-highlighted rows were hard to distinguish in the Inbox and other list views.

## Root cause

`ListEntity`, `CompanyListEntity`, and `InboxCard` used low-opacity backgrounds for their interactive states.

## Fix

The affected row components apply the full hover color for the highlighted state and a 65% hover color on pointer hover.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
