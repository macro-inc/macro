---
pr: 10458
title: "fix(marketing): product page polish and a fuller Spreadsheets page"
date: 2026-11-12
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/app/routes/RouteEmail.tsx"
  - "apps/marketing/src/app/routes/RouteTasks.tsx"
  - "apps/marketing/src/features/documentation/components/page-outline-labels.ts"
  - "apps/marketing/src/features/marketing/components/HomepageResources.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.tsx"
  - "apps/marketing/src/features/marketing/components/TutorialVideoEmbed.tsx"
  - "apps/marketing/src/features/marketing/components/email/frozen/EmailThread.tsx"
  - "apps/marketing/src/features/marketing/components/homepage-pipeline-demo.css"
  - "apps/marketing/src/features/marketing/components/spreadsheets/SheetGrid.tsx"
  - "apps/marketing/src/features/marketing/components/spreadsheets/SheetStories.tsx"
  - "apps/marketing/src/features/marketing/components/spreadsheets/SpreadsheetStories.tsx"
  - "apps/marketing/src/features/marketing/components/spreadsheets/sheet-stories.css"
  - "apps/marketing/src/features/marketing/components/tasks/EmailTaskDemo.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/email-task-demo.css"
  - "apps/marketing/src/features/marketing/components/tutorial-video-embed.css"
  - "apps/marketing/src/features/marketing/components/workspace-story.css"
  - "apps/marketing/src/features/marketing/components/workspace/frozen/TaskComposer.tsx"
  - "apps/marketing/src/features/marketing/core/product-introductions.ts"
  - "apps/marketing/src/features/marketing/core/workspace-features.ts"
  - "apps/marketing/src/features/marketing/primitives/preloadTutorialPreview.test.ts"
  - "apps/marketing/src/features/marketing/primitives/preloadTutorialPreview.ts"
  - "apps/marketing/src/features/marketing/views/WorkspaceFeaturePage.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): product page polish and a fuller Spreadsheets page

[#10458](https://github.com/macro-inc/macro/pull/10458), merged 2026-11-12.

## Symptom

Compact CRM demo cards wrapped or overflowed, and product hero frames could pop in after
navigation. The email-to-task demo only showed the finished task, and the spreadsheet
page lacked visuals for later sections.

## Root cause

The compact pipeline inherited wide layout spacing, the hero image began loading after
page navigation, and the product pages used static or incomplete demo content.

## Fix

`apps/marketing/src/features/marketing/components/homepage-pipeline-demo.css` tightens
the compact cards. `SiteHeader.tsx` primes hero images via `preloadTutorialPreview`, and
`TutorialVideoEmbed.tsx` handles frame readiness. Email and Tasks use `EmailTaskDemo`,
and the spreadsheet page adds visual walkthroughs.

## How it was found

_not recorded_

## Prevention

`apps/marketing/src/features/marketing/primitives/preloadTutorialPreview.test.ts` covers
hero preloading.

## Prior art

None found.
