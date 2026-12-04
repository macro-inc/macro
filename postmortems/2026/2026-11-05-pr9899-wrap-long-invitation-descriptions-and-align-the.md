---
pr: 9899
title: "fix(email): wrap long invitation descriptions and align the guest row"
date: 2026-11-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-message/browser-test/invitation.browser.e2e.ts"
  - "apps/web/src/features/email-message/browser-test/invitation.html"
  - "apps/web/src/features/email-message/browser-test/invitation.tsx"
  - "apps/web/src/features/email-message/browser-test/playwright.config.ts"
  - "apps/web/src/features/email-message/browser-test/vite.config.ts"
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(email): wrap long invitation descriptions and align the guest row

[#9899](https://github.com/macro-inc/macro/pull/9899), merged 2026-11-05.

## Symptom

A long unbroken invitation description could clip at the card edge, and guest names sat below their icon.

## Root cause

`break-words` overrode the anywhere-wrap declaration, preserving a min-content width too large for the pane.

## Fix

Use `wrap-anywhere` on the description and adjust the guest row alignment. Preserve the mobile hit area for expanding the guest list.

## How it was found

_not recorded_

## Prevention

Added a desktop and phone Playwright regression under `features/email-message/browser-test/` for wrapping, guest alignment, and the touch target.

## Prior art

None found.
