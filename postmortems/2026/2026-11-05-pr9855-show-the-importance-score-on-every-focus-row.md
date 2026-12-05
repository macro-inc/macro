---
pr: 9855
title: "fix(email): show the importance score on every Focus row, except on phones"
date: 2026-11-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts"
  - "apps/web/src/features/email-view/browser-test/focus-rows.tsx"
  - "apps/web/src/features/email-view/components/EmailFocusBadges.test.tsx"
  - "apps/web/src/features/email-view/components/EmailFocusBadges.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): show the importance score on every Focus row, except on phones

[#9855](https://github.com/macro-inc/macro/pull/9855), merged 2026-11-05.

## Symptom

Focus rows hid their importance meter under the default Most recent sort.

## Root cause

The score view in `EmailFocusBadges.tsx` gated the meter on the sort prop.

## Fix

The meter renders under either sort on desktop and tablet. It stays hidden on narrow touch layouts so the due date fits.

## How it was found

_not recorded_

## Prevention

`email-view/browser-test/focus-rows.browser.e2e.ts` checks visible and hidden meters at desktop and touch widths.

## Prior art

None found.
