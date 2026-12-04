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
source: backfilled
---

# fix(marketing): smooth mobile transitions and refine homepage demos

[#7343](https://github.com/macro-inc/macro/pull/7343), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The homepage bubbles now prepare their animation layers before scrolling, batch scroll updates, and avoid repeatedly seeking inactive effects. The constellation stays readable for about 100px longer before transitioning to the workspace or open-source section.

- Use blue link colors for agent/person mentions on the homepage, sample workspace, and shared feature-page demos.
- Keep “The unified workspace / for your company.” on two lines on mobile with responsive heading sizing.
- Remove the Julia/setup and Thursday follow-up paragraph from the sample email, reduce the compose base height from 560px to 500px, and reduce its body minimum height. Mobile still grows to fit wrapped text.
- Add regression coverage for animation preparation, scroll batching, delayed departure, cleanup, and reduced motion.

Validation:
- Six targeted tests pass (`animateOpenSource.test.ts` and `HomepageStandaloneDemos.test.tsx`).
- Marketing TypeScript check passes.
- Biome passes for all six changed TS/TSX files using the repository web configuration; `git diff --check` passes.
- Verified the scroll transitions and desktop/mobile layouts in the browser; rechecked mobile heading, blue mentions, and shortened compose against current main.
- `just check` was attempted but is blocked locally by Biome’s cross-directory root panic and missing oxlint/ast-grep native binaries.

Based on current main after the marketing app moved to `apps/marketing`; preserves the newer custom hero title/description support.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/marketing/components/animateOpenSource.test.ts`

## Prior art

_not recorded_
