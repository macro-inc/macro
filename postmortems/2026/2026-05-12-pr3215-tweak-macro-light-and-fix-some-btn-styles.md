---
pr: 3215
title: "fix(style): tweak macro light and fix some btn styles"
date: 2026-05-12
area: "style"
crates: []
paths:
  - "js/app/packages/app/component/ChatWithAgentButton.tsx"
  - "js/app/packages/app/component/PreviewPanel.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitToolbar.tsx"
  - "js/app/packages/block-email/component/TopBar.tsx"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
  - "js/app/packages/block-md/component/FormatTools.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "js/app/packages/theme/constants.ts"
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix(style): tweak macro light and fix some btn styles

[#3215](https://github.com/macro-inc/macro/pull/3215), merged 2026-05-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`theme/constants.ts` adjusts built-in theme depth and background colors. `ChatWithAgentButton.tsx`, `PreviewPanel.tsx`, and other toolbar components adjust button depth, color, and spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
