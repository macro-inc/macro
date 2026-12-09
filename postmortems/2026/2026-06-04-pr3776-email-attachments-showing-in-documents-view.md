---
pr: 3776
title: "fix(soup): email attachments showing in documents view"
date: 2026-06-04
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
severity: user-facing
source: enriched
---

# fix(soup): email attachments showing in documents view

[#3776](https://github.com/macro-inc/macro/pull/3776), merged 2026-06-04.

## Symptom

Email attachments appeared in the Documents view.

## Root cause

The document tab presets lacked an `isEmailAttachment` constraint.

## Fix

`soup-filter-presets.ts` adds `isEmailAttachment: false` to the affected document presets. Documents queries now exclude email attachments.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
