---
pr: 802
title: "fix(UI): style share modal, fix(Dock): fix brock signup wordwrap, feat(themes): added black bezel mode"
date: 2026-01-06
area: "ui"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/dock/BasicTierLimit.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-channel/component/MarkdownArea.tsx"
  - "js/app/packages/block-theme/constants.ts"
  - "js/app/packages/block-theme/signals/themeSignals.ts"
  - "js/app/packages/core/component/DeprecatedTextButton.tsx"
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(UI): style share modal, fix(Dock): fix brock signup wordwrap, feat(themes): added black bezel mode

[#802](https://github.com/macro-inc/macro/pull/802), merged 2026-01-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ForwardToChannel.tsx` focuses the recipient selector on mount and renders the group-send option as a checkbox. `themeSignals.ts` adds a persisted black-bezel setting that controls the page background, and `GlobalHotkeys.tsx` adds a shortcut for it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
