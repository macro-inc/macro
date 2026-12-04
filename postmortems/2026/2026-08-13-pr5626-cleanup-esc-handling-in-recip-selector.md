---
pr: 5626
title: "fix(recip-selector): cleanup esc handling in recip selector"
date: 2026-08-13
area: "recip-selector"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tooltip.tsx"
  - "apps/web/src/features/block-channel/component/Compose.tsx"
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/compose/ComposeSubject.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(recip-selector): cleanup esc handling in recip selector

[#5626](https://github.com/macro-inc/macro/pull/5626), merged 2026-08-13.

## Symptom

_not recorded_

## Root cause

Escape needed to coordinate closing the recipient selector and blurring the surrounding compose field.

## Fix

Update Escape handling in `RecipientSelector.tsx`, the email reply and compose inputs, and channel `Compose.tsx`. Enable the channel recipient menu's Escape close behavior and explicitly blur the email fields that handle Escape.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5555](https://github.com/macro-inc/macro/pull/5555): Earlier fix to recipient combo box focus handling.
