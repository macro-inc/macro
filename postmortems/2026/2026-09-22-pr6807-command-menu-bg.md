---
pr: 6807
title: "fix(tutorial): command menu bg"
date: 2026-09-22
area: "tutorial"
crates:
  - "web"
paths:
  - "apps/web/src/features/onboarding/lessons/command-k.tsx"
severity: user-facing
source: enriched
---

# fix(tutorial): command menu bg

[#6807](https://github.com/macro-inc/macro/pull/6807), merged 2026-09-22.

## Symptom

The command menu in the onboarding lesson lacked its dialog background.

## Root cause

The wrapper in `onboarding/lessons/command-k.tsx` had size and clipping classes without a dialog background.

## Fix

The wrapper adds `bg-dialog` and rounded corners. The command menu uses the dialog surface in the lesson.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
