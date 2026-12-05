---
pr: 3115
title: "fix(ai): button no border"
date: 2026-05-06
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
severity: user-facing
source: enriched
---

# fix(ai): button no border

[#3115](https://github.com/macro-inc/macro/pull/3115), merged 2026-05-06.

## Symptom

A button in the AI chat input had a visible border.

## Root cause

`ChatInput.tsx` used the `base` button variant for that control.

## Fix

The button uses the `ghost` variant and sets `text-ink`. This removes the border while preserving the text color.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
