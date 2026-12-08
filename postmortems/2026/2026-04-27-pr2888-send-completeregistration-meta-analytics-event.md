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
source: enriched
---

# fix(analytics): Send CompleteRegistration meta analytics event

[#2888](https://github.com/macro-inc/macro/pull/2888), merged 2026-04-27.

## Symptom

Signup conversions recorded as Lead could not be used for the intended value-optimization campaign.

## Root cause

`MobileWebSignupSent` and the calendar analytics sink used the Lead event, which the campaign setup did not support.

## Fix

`MobileWebSignupSent.tsx` emits both Lead and CompleteRegistration with the same payload. `launch.tsx` drops its Lead emission, and `rust/cloud-storage/cal/src/outbound/analytics_client.rs` sends CompleteRegistration.

## How it was found

The campaign setup exposed that Lead was unsupported for value optimization.

## Prevention

No new regression test added.

## Prior art

None found.
