---
pr: 13388
title: "fix(email): tidy thread header actions: unread envelope, no accents, no CRM eye button"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/regular/envelope-dot.svg"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-email/views/email-thread-parts.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/privacy/thread-menu-fixture.tsx"
  - "apps/web/src/features/crm/components/thread-exclusion-button.tsx"
  - "apps/web/src/features/crm/thread-exclusion-adapter.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(email): tidy thread header actions: unread envelope, no accents, no CRM eye button

[#13388](https://github.com/macro-inc/macro/pull/13388), merged 2026-12-03.

## Symptom

The email thread header used inconsistent read and completion icons and duplicated the CRM exclusion action.

## Root cause

`useEmailThreadTools.tsx` used a plain envelope for Mark as unread and accent styling for other actions. The header and title menu both exposed the exclusion control.

## Fix

Use `envelope-dot.svg` for Mark as unread and the normal icon color for read and completion actions. Keep CRM exclusion in the thread menus.

## How it was found

_not recorded_

## Prevention

Updated the CRM thread menu regression in `crm/browser-test/privacy/privacy.browser.e2e.ts`.

## Prior art

- [#11096](https://github.com/macro-inc/macro/pull/11096): Updated the thread exclusion controls that this change consolidates.
