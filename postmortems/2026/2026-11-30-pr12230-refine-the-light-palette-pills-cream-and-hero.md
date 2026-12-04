---
pr: 12230
title: "fix(website): refine the light palette: pills, cream and hero previews"
date: 2026-11-30
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/index.html"
  - "apps/marketing/public/video/tutorials/agents-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/calendar-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/calls-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/chat-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/crm-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/docs-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/drive-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/github-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/home-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/mail-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/scheduling-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/tasks-preview-light.jpg"
  - "apps/marketing/scripts/verifyDemo.ts"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/app/routes/RoutePricing.css"
  - "apps/marketing/src/app/routes/partners-hero.css"
  - "apps/marketing/src/assets/homepage/agents-light.webp"
  - "apps/marketing/src/assets/homepage/calendar-light.webp"
  - "apps/marketing/src/assets/homepage/call-light.webp"
  - "apps/marketing/src/assets/homepage/calls-light.webp"
  - "apps/marketing/src/assets/homepage/chat-light.webp"
  - "apps/marketing/src/assets/homepage/chat-thread-light.webp"
  - "apps/marketing/src/assets/homepage/crm-board-light.webp"
  - "apps/marketing/src/assets/homepage/crm-light.webp"
  - "apps/marketing/src/assets/homepage/docs-light.webp"
  - "apps/marketing/src/assets/homepage/docs-split-light.webp"
  - "apps/marketing/src/assets/homepage/home-light.webp"
  - "apps/marketing/src/assets/homepage/inbox-light.webp"
  - "apps/marketing/src/assets/homepage/mail-light.webp"
  - "apps/marketing/src/assets/homepage/mail-thread-light.webp"
  - "apps/marketing/src/assets/homepage/pull-request-light.webp"
  - "apps/marketing/src/assets/homepage/tasks-board-light.webp"
  - "apps/marketing/src/assets/homepage/tasks-light.webp"
  - "apps/marketing/src/features/documentation/components/documentation-navigation.css"
  - "apps/marketing/src/features/marketing/components/benefits/benefit-page.css"
  - "apps/marketing/src/features/marketing/components/homepage/homepage-screen.css"
  - "apps/marketing/src/features/marketing/components/homepage/homepage-sections.css"
  - "apps/marketing/src/features/marketing/components/homepage/macro-homepage.css"
  - "apps/marketing/src/features/marketing/components/page-aura.css"
  - "apps/marketing/src/features/marketing/components/tutorial-video-embed.css"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "apps/marketing/src/features/setup/sitePalette.test.ts"
  - "apps/marketing/src/features/setup/sitePalette.ts"
  - "apps/marketing/start.html"
severity: user-facing
source: enriched
---

# fix(website): refine the light palette: pills, cream and hero previews

[#12230](https://github.com/macro-inc/macro/pull/12230), merged 2026-11-30.

## Symptom

On the marketing site's light theme, homepage pills stayed dark, hero previews could clip at the left edge, and darker layers showed around rounded corners.

## Root cause

Website light styles reused dark preview placement and overlays, and the cream palette inherited the product module's color wash.

## Fix

Update the cream palette and its initial HTML styling. Adjust the light hero framing and homepage pill treatment to match pale previews.

## How it was found

A browser pass identified the contrast, clipping, and corner issues.

## Prevention

`apps/marketing/src/features/setup/sitePalette.test.ts` and the homepage and demo verification scripts reflect the revised light palette.

## Prior art

- [#7907](https://github.com/macro-inc/macro/pull/7907): Changed the cream website theme this patch refines.
