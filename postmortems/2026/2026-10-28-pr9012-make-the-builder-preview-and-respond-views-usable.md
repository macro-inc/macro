---
pr: 9012
title: "fix(forms): make the builder, preview and respond views usable on phones"
date: 2026-10-28
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileCreateMenu.tsx"
  - "apps/web/src/features/block-form/components/builder/builder-chrome.test.tsx"
  - "apps/web/src/features/block-form/components/builder/builder-chrome.tsx"
  - "apps/web/src/features/block-form/components/builder/draft-input.test.tsx"
  - "apps/web/src/features/block-form/components/builder/draft-input.tsx"
  - "apps/web/src/features/block-form/form-block.tsx"
  - "apps/web/src/features/block-form/form-respond-page.tsx"
  - "apps/web/src/features/block-form/views/builder-view.tsx"
  - "docs/agent-guide/forms.md"
severity: user-facing
source: enriched
---

# fix(forms): make the builder, preview and respond views usable on phones

[#9012](https://github.com/macro-inc/macro/pull/9012), merged 2026-10-28.

## Symptom

At phone width, form builder tabs were difficult to tap, controls overflowed, and Preview and Respond content was obscured by system chrome.

## Root cause

The builder used desktop header constraints and an inline actions row. The response scroller omitted safe-area and dock spacing.

## Fix

Move tabs into the mobile page and put builder actions in a mobile Add menu. Allow the title to wrap and reserve safe-area and dock space in the response view.

## How it was found

_not recorded_

## Prevention

Add or update `builder-chrome.test.tsx` and `draft-input.test.tsx` under `apps/web/src/features/block-form/components/builder/`.

## Prior art

None found.
