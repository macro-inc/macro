---
pr: 7711
title: "fix(web): remove 'Edit with AI' document button"
date: 2026-10-07
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentAiEditBar.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
severity: user-facing
source: backfilled
---

# fix(web): remove 'Edit with AI' document button

[#7711](https://github.com/macro-inc/macro/pull/7711), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Deleted `DocumentAiEditBar.tsx` component
- Removed the component's usage from `Notebook.tsx`
- Cleaned up unused imports (`useFeatureFlag`, `enableInlineAiEditing`, `canEdit`)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
