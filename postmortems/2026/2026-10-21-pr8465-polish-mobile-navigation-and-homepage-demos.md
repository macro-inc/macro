---
pr: 8465
title: "fix(marketing): polish mobile navigation and homepage demos"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyCrmMotion.ts"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/app/components/featureGraphics/DocsMarkdownScene.test.tsx"
  - "apps/marketing/src/app/components/featureGraphics/DocsMarkdownScene.tsx"
  - "apps/marketing/src/features/marketing/components/HomepageCrm.tsx"
  - "apps/marketing/src/features/marketing/components/HomepagePlayback.test.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.test.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.tsx"
  - "apps/marketing/src/features/marketing/components/demo-mentions.css"
  - "apps/marketing/src/features/marketing/components/homepage-closing-content.css"
  - "apps/marketing/src/features/marketing/components/homepage-crm.css"
  - "apps/marketing/src/features/marketing/components/site-navigation.css"
  - "apps/marketing/src/features/marketing/components/workspace-story.css"
  - "apps/marketing/src/features/setup/cream-preview.css"
severity: user-facing
source: backfilled
---

# fix(marketing): polish mobile navigation and homepage demos

[#8465](https://github.com/macro-inc/macro/pull/8465), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Mobile navigation was oversized and showed page content through its dark surface. Homepage demos also had crowded section boundaries, neutralized mention colors, a misleading comment anchor, and CRM drag copies that changed geometry at pickup and drop.

## Fix

- Use an opaque, theme-matched mobile menu with grouped two-column links, comfortable tap targets, and an X close button.
- Keep the Documents-to-Agents mobile gap compact and remove the duplicate blog/footer divider.
- Restore readable person and agent mention tints; attach the sample date-check comment to its date using Macro’s actual yellow comment styling.
- Remove CRM playback controls and faded duplicate cards. Align board and drag geometry, disable hover/cursor easing, and use a single viewport transform for moving objects.
- Add browser checks for mention colors, section spacing, and CRM pickup/drop bounds, and update the website guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/app/components/featureGraphics/DocsMarkdownScene.test.tsx`
- `apps/marketing/src/features/marketing/components/HomepagePlayback.test.tsx`
- `apps/marketing/src/features/marketing/components/SiteHeader.test.tsx`

## Prior art

_not recorded_
