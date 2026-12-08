---
pr: 8140
title: "fix(email): open Cc and Bcc from the keyboard in replies"
date: 2026-10-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/playwright.app.config.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys.html"
  - "apps/web/src/features/email-compose/primitives/cc-bcc-hotkeys.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): open Cc and Bcc from the keyboard in replies

[#8140](https://github.com/macro-inc/macro/pull/8140), merged 2026-10-18.

## Symptom

Command+Shift+C copied the thread link in email replies instead of opening Cc, and
Command+Shift+B did not open Bcc.

## Root cause

Only new email compose registered the recipient shortcuts, so the reply scope let those
keys fall through to the enclosing split or browser.

## Fix

`apps/web/src/features/email-compose/primitives/cc-bcc-hotkeys.ts` registers the
shortcuts for both compose layouts. `views/reply-input.tsx` registers them on the reply
scope, expands recipients when needed, and focuses the mounted field.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts` covers
recipient shortcuts and focus in the composer.

## Prior art

None found.
