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
source: enriched
---

# fix(marketing): polish mobile navigation and homepage demos

[#8465](https://github.com/macro-inc/macro/pull/8465), merged 2026-10-21.

## Symptom

The mobile marketing menu let page content show through. Homepage demo transitions and document annotations also had visible layout and styling issues.

## Root cause

The menu surface was translucent, and the CRM demo's drag handoffs used inconsistent geometry.

## Fix

The mobile header uses an opaque theme surface, grouped links, and an explicit close control. The demos adjust spacing, mention and comment styling, and CRM drag handoffs.

## How it was found

_not recorded_

## Prevention

`apps/marketing/scripts/verifyCrmMotion.ts` checks drag geometry on mobile and desktop, and `apps/marketing/src/features/marketing/components/SiteHeader.test.tsx` covers the header.

## Prior art

None found.
