---
pr: 4443
title: "fix: RecipientSelector to preserve filtered-out selected options"
date: 2026-07-02
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix: RecipientSelector to preserve filtered-out selected options

[#4443](https://github.com/macro-inc/macro/pull/4443), merged 2026-07-02.

## Symptom

Searching the recipient picker could silently clear selected recipients that disappeared from the visible results.

## Root cause

The combobox resolved selections against its `options` prop, which `RecipientSelector` provided as the filtered list.

## Fix

Keep the filtered-out selections in the collection using `optionsWithSelected`. Use `visibleOptionKeys` in `defaultFilter` to keep those entries hidden from the dropdown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
