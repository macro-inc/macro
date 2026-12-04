---
pr: 638
title: "fix[email]: send button improvements"
date: 2025-12-15
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/core/component/Hotkey.tsx"
  - "js/app/packages/core/component/Menu.tsx"
severity: user-facing
source: enriched
---

# fix[email]: send button improvements

[#638](https://github.com/macro-inc/macro/pull/638), merged 2025-12-15.

## Symptom

The email send menu did not show a shortcut for sending without marking the message done.

## Root cause

The send-only `MenuItem` in `BaseInput.tsx` had no `hotkeyToken`.

## Fix

`BaseInput.tsx` passes `TOKENS.email.send` to the send-only item and shortens the primary send label. `Menu.tsx` renders the shortcut with `Hotkey` and plus separators.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
