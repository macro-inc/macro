---
pr: 3376
title: "fix(ui): add scroll to emails"
date: 2026-05-19
area: "ui"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/component/compose/ComposeBody.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
severity: user-facing
source: enriched
---

# fix(ui): add scroll to emails

[#3376](https://github.com/macro-inc/macro/pull/3376), merged 2026-05-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`BaseInput.tsx` and `ComposeBody.tsx` use the shared `Scroll` component for email editor content. `Compose.tsx` hides overflow at the outer compose container so the body owns scrolling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
