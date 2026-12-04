---
pr: 2888
title: "fix(analytics): Send CompleteRegistration meta analytics event"
date: 2026-04-27
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/MobileWebSignupSent.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/launch.tsx"
  - "rust/cloud-storage/cal/src/outbound/analytics_client.rs"
severity: user-facing
source: backfilled
---

# fix(analytics): Send CompleteRegistration meta analytics event

[#2888](https://github.com/macro-inc/macro/pull/2888), merged 2026-04-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Need to send CompleteRegistration Meta event because we can't run a Maximize Value campaign with the existing Lead event type.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
