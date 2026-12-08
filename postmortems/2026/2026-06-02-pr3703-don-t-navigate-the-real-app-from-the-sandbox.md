---
pr: 3703
title: "fix(onboarding): don't navigate the real app from the sandbox command menu"
date: 2026-06-02
area: "onboarding"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/command-k.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): don't navigate the real app from the sandbox command menu

[#3703](https://github.com/macro-inc/macro/pull/3703), merged 2026-06-02.

## Symptom

Selecting a sandbox item in the onboarding Command-K lesson could navigate the real app and show an unauthorized error.

## Root cause

The lesson reused `CommandMenuInner`, whose selection handler ran its normal action after invoking the lesson callback.

## Fix

Add `disableDefaultAction` to `CommandMenuInner` and enable it in the Command-K lesson. The selection can complete the lesson and close the menu without dispatching the normal action.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
