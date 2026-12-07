---
pr: 8395
title: "fix(mobile): reserve top chrome in CRM and detail views"
date: 2026-10-20
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/entity-detail/EntityDetailTopBar.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/features/crm/browser-test/mobile-insets.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/mobile-insets.html"
  - "apps/web/src/features/crm/browser-test/mobile-insets.tsx"
  - "apps/web/src/features/crm/components/record-overview.tsx"
  - "apps/web/src/features/crm/components/record-section.tsx"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/media/mobile-insets/contact-phone.png"
  - "docs/agent-guide/media/mobile-insets/crm-phone.png"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(mobile): reserve top chrome in CRM and detail views

[#8395](https://github.com/macro-inc/macro/pull/8395), merged 2026-10-20.

## Symptom

On touch devices, CRM record content could sit beneath the status bar and floating navigation. Project detail navigation also missed safe-area spacing.

## Root cause

Affected layouts reserved the status bar alone or omitted the top inset, despite additional floating chrome.

## Fix

`EntityDetailTopBar.tsx` and `ViewShell.tsx` use the full mobile content inset. CRM and detail layouts reserve it once at the header or scroller that owns the spacing.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/browser-test/mobile-insets.browser.e2e.ts` checks the layout on phone, tablet, and desktop.

## Prior art

None found.
