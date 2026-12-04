---
pr: 1218
title: "fix(ai): multi line input"
date: 2026-01-28
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
severity: user-facing
source: enriched
---

# fix(ai): multi line input

[#1218](https://github.com/macro-inc/macro/pull/1218), merged 2026-01-28.

## Symptom

The AI composer could choose the wrong single-line or multiline layout.

## Root cause

The multiline memo in `useChatInput.tsx` measured the markdown state's ref and did not exclude blank text.

## Fix

Measure the rendered editor div using `mdRef` and retain the text as a reactive dependency. Return single-line mode for empty or whitespace-only input.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
