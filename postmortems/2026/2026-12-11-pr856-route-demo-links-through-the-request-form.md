---
pr: 856
title: "fix(marketing): route demo links through the request form"
date: 2026-12-11
area: "marketing"
crates:
  - "marketing"
  - "docs"
paths:
  - "apps/docs/support.mdx"
  - "apps/docs/switch-to-macro.mdx"
  - "apps/marketing/README.md"
  - "apps/marketing/src/app/components/featureGraphics/DocsMarkdownScene.test.tsx"
  - "apps/marketing/src/app/components/featureGraphics/DocsMarkdownScene.tsx"
  - "apps/marketing/src/app/components/sections/MigrationPaths.test.tsx"
  - "apps/marketing/src/app/routes/RouteCrm.tsx"
  - "apps/marketing/src/app/routes/RouteTasks.tsx"
  - "apps/marketing/src/app/utils/utilCta.tsx"
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx"
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.tsx"
  - "apps/marketing/src/features/marketing/components/demo-booking-dialog.css"
  - "apps/marketing/src/features/marketing/components/sales/DemoBookingInline.tsx"
  - "apps/marketing/src/features/marketing/components/sales/SalesCalculator.tsx"
  - "apps/marketing/src/features/marketing/core/navigation.ts"
  - "apps/marketing/src/features/marketing/views/SalesPage.tsx"
severity: user-facing
source: written
---

# fix(marketing): route demo links through the request form

[#856](https://github.com/macro-inc/macro-internal/pull/856).

## Symptom

Visitors could book a demo from a website link without submitting their team size or reason for requesting a demo.

## Root cause

The homepage used the demo Form. The shared header on other pages, the sales CTA helper, the tour embed, and two guide links still pointed directly to the demo calendar.

## Fix

Route the website links and inline embed to the same published Form. Keep the standalone Form fallback and the in-place calendar after an eligible submission.

## How it was found

A booking with missing intake answers led to a check of the live website links and booking record.

## Prevention

The dialog tests verify the Form link, including the Pricing click path and standalone fallback. The release scan checked compiled HTML and JavaScript for direct demo calendar URLs.

## Prior art

[PR #806](https://github.com/macro-inc/macro-internal/pull/806) introduced the homepage Form flow and retained direct booking links elsewhere.
[PR #8054](https://github.com/macro-inc/macro/pull/8054) used a separate inline frame on the tour page, so its destination and fallback needed the same update.
