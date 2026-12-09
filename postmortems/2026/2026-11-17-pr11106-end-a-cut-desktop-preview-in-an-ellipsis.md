---
pr: 11106
title: "fix(email): end a cut desktop preview in an ellipsis"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts"
  - "apps/web/src/features/entity/composed/list-entity/email.tsx"
severity: user-facing
source: enriched
---

# fix(email): end a cut desktop preview in an ellipsis

[#11106](https://github.com/macro-inc/macro/pull/11106), merged 2026-11-17.

## Symptom

Desktop email list previews could cut off a word without an ellipsis.

## Root cause

 `EmailWideContent` put the truncation class on an inline flex box, so text overflow
clipped instead of drawing an ellipsis.

## Fix

`apps/web/src/features/entity/composed/list-entity/email.tsx` removes the snippet's flex
container classes while keeping it a flex item in the row. The text block can render the
ellipsis.

## How it was found

The desktop row fixture reproduced clipped text without an ellipsis at multiple widths.

## Prevention

`apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts` checks
ellipsis behavior across row widths.

## Prior art

None found.
