---
pr: 9905
title: "fix(channel): center composer buttons and drop the send button edge"
date: 2026-11-05
area: "channel"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/SendButton.tsx"
  - "apps/web/src/features/channel/Input/Layout.module.css"
  - "apps/web/src/features/channel/Input/browser-test/spacing.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(channel): center composer buttons and drop the send button edge

[#9905](https://github.com/macro-inc/macro/pull/9905), merged 2026-11-05.

## Symptom

In the one-line channel or comment composer, action buttons sat below the text center and the send button showed a stray ring.

## Root cause

The 32-pixel actions bottom-aligned within the taller single-line editor. The raised send button outline used a box shadow that `border-0` did not clear.

## Fix

`Layout.module.css` gives action rows the single-line editor's height so the buttons center. `SendButton.tsx` removes the raised finish inside the already framed composer.

## How it was found

_not recorded_

## Prevention

`channel/Input/browser-test/spacing.browser.e2e.ts` covers alignment and the send button finish.

## Prior art

None found.
