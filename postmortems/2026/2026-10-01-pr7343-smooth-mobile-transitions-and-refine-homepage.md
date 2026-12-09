---
pr: 7343
title: "fix(marketing): smooth mobile transitions and refine homepage demos"
date: 2026-10-01
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/HomepageUnification.tsx"
  - "apps/marketing/src/features/marketing/components/animateDemoEntrance.ts"
  - "apps/marketing/src/features/marketing/components/animateOpenSource.test.ts"
  - "apps/marketing/src/features/marketing/components/animateOpenSource.ts"
  - "apps/marketing/src/features/marketing/components/demo-mentions.css"
  - "apps/marketing/src/features/marketing/components/email/email-demos.css"
  - "apps/marketing/src/features/marketing/components/homepage-email-compose.css"
  - "apps/marketing/src/features/marketing/components/workspace-story.css"
  - "apps/marketing/src/features/marketing/primitives/createEmailDemoGeneration.ts"
  - "apps/marketing/src/features/setup/components/WelcomeSteps.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): smooth mobile transitions and refine homepage demos

[#7343](https://github.com/macro-inc/macro/pull/7343), merged 2026-10-01.

## Symptom

Homepage transitions on mobile interrupted the constellation early and repeatedly updated inactive animations.

## Root cause

_not recorded_

## Fix

Prepare animation layers ahead of scrolling and batch active animation updates in the homepage animation code. Extend the constellation's visible range and adjust the responsive heading, mention colors, and sample compose sizing.

## How it was found

_not recorded_

## Prevention

Add animation regression coverage in `apps/marketing/src/features/marketing/components/animateOpenSource.test.ts`.

## Prior art

None found.
