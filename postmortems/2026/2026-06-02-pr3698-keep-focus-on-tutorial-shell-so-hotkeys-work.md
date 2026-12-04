---
pr: 3698
title: "fix(onboarding): keep focus on tutorial shell so hotkeys work immediately"
date: 2026-06-02
area: "onboarding"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboardingModal.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): keep focus on tutorial shell so hotkeys work immediately

[#3698](https://github.com/macro-inc/macro/pull/3698), merged 2026-06-02.

## Symptom

The interactive tutorial's keyboard shortcuts did nothing until the user clicked inside the modal.

## Root cause

Kobalte's dialog autofocus took focus from the onboarding shell after `onMount`, deactivating its detached hotkey scope.

## Fix

`InteractiveOnboardingModal.tsx` prevents dialog autofocus and returns focus to the active split when it closes. `InteractiveOnboarding.tsx` restores shell focus when it falls to the page body, except while Command+K is open or the shell is detached.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
