---
pr: 2404
title: "fix(onboarding): fix mobile layout, skip on touch, add referral hint"
date: 2026-04-07
area: "onboarding"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/invite-modal.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/choose-plan.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/command-k.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/email-invite.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/welcome.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): fix mobile layout, skip on touch, add referral hint

[#2404](https://github.com/macro-inc/macro/pull/2404), merged 2026-04-07.

## Symptom

Onboarding needed a touch layout and a way past keyboard-driven lessons on touch devices. The invite dialog did not explain the referral benefit.

## Root cause

The keyboard-oriented onboarding layout and steps in `InteractiveOnboarding.tsx` were used on touch devices.

## Fix

Use a single-column touch layout and adjust touch progression in `js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx`. Add referral information and invitation controls in `js/app/packages/app/component/app-sidebar/invite-modal.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
