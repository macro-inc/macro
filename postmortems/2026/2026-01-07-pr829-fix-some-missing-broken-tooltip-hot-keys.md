---
pr: 829
title: "fix(core): fix some missing/broken tooltip hot keys"
date: 2026-01-07
area: "core"
crates: []
paths:
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: enriched
---

# fix(core): fix some missing/broken tooltip hot keys

[#829](https://github.com/macro-inc/macro/pull/829), merged 2026-01-07.

## Symptom

The dock settings tooltip omitted its keyboard shortcut, and the split-close tooltip showed an unrelated shortcut.

## Root cause

In `Dock.tsx`, the settings tooltip was a plain string, while `SplitCloseButton` used the window-close token for a split control.

## Fix

Render the settings label through `LabelAndHotKey` with `TOKENS.global.toggleSettings`. Drop the window-close token from the split-close label in `SplitHeader.tsx` and update the dock AI icon.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
