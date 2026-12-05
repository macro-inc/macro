---
pr: 5555
title: "fix(recipient-selector): fix focus lock in recip selector combo box"
date: 2026-08-10
area: "recipient-selector"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(recipient-selector): fix focus lock in recip selector combo box

[#5555](https://github.com/macro-inc/macro/pull/5555), merged 2026-08-10.

## Symptom

The recipient combobox could lock focus when the selector autofocused.

## Root cause

The open state allowed the options popup to open before any input change on mount.

## Fix

In `apps/web/src/lib/core/component/RecipientSelector.tsx`, initialize the combo box closed and route opening through `setComboboxOpen`. Suppress opening for the initial autofocus until the input changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5434](https://github.com/macro-inc/macro/pull/5434): previously addressed recipient selector focus and layout.
