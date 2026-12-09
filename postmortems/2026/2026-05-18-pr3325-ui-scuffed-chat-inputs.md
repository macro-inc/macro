---
pr: 3325
title: "fix(ui) scuffed chat inputs"
date: 2026-05-18
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/block-email/component/AttachmentPill.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/BottomReplyButtons.tsx"
  - "js/app/packages/block-email/component/MessageActions.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
  - "js/app/packages/ui/components/Button.tsx"
  - "js/app/packages/ui/components/Tooltip.tsx"
severity: user-facing
source: enriched
---

# fix(ui) scuffed chat inputs

[#3325](https://github.com/macro-inc/macro/pull/3325), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`BaseInput.tsx` and `ComposeToolbar.tsx` update email send controls to use a paper-plane icon, and `BaseInput.tsx` uses the shared `Button`. `SoupChatInput.tsx` removes the separate background shortcut hint and its focus tracking.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
