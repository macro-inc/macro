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
source: backfilled
---

# fix(mobile): reserve top chrome in CRM and detail views

[#8395](https://github.com/macro-inc/macro/pull/8395), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

On touch devices, company/contact content could begin underneath the status bar and floating navigation. Reviews reserved only the status-bar inset, and project detail navigation did not reserve it.

## Fix

- Reserve the full top content inset for CRM record overviews, associated tabs, and loading states; consume it once when an in-flow header owns the spacing.
- Make collection headers account for floating navigation and move project detail controls below the safe area.
- Add phone, tablet, and desktop browser layout regressions, and document inset ownership for future agents.

The screenshots below show production layout components with local fixture content and a simulated 47px top safe area. Authenticated routes and native devices were not exercised.

| CRM collection | Contact overview |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/mobile-insets.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/mobile-insets.html`
- `apps/web/src/features/crm/browser-test/mobile-insets.tsx`

## Prior art

_not recorded_
