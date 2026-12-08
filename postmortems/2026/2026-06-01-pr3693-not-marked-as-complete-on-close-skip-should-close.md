---
pr: 3693
title: "fix(onboarding): not marked as complete on close, skip should close"
date: 2026-06-01
area: "onboarding"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboardingModal.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): not marked as complete on close, skip should close

[#3693](https://github.com/macro-inc/macro/pull/3693), merged 2026-06-01.

## Symptom

Closing onboarding could leave the tutorial incomplete. Selecting Skip moved to an end phase instead of closing the modal.

## Root cause

`InteractiveOnboardingModalLayout` marked completion only from its first-time skip path, and that path set the phase to `end`.

## Fix

`js/app/packages/app/component/interactive-onboarding/InteractiveOnboardingModal.tsx` moves the completion mutation to the outer modal's close path. Skip calls `onClose`, so it uses the same completion flow.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
