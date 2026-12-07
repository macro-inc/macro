---
pr: 3129
title: "fix(style): fix email thread styling, add rail color token, tweak channel flag styles to be more legible"
date: 2026-05-08
area: "style"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-email/component/CollapsedMessage.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/channel/Message/MessageFlag.tsx"
  - "js/app/packages/channel/Thread/ThreadRail.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyButton.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyInputConnector.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyRailDecorations.tsx"
  - "js/app/packages/channel/Thread/ThreadTypingIndicator.tsx"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix(style): fix email thread styling, add rail color token, tweak channel flag styles to be more legible

[#3129](https://github.com/macro-inc/macro/pull/3129), merged 2026-05-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`app/index.css` defines a shared rail color, and channel rail components use it for thread connectors. The email thread updates its focus styling and the conditions for drawing connectors around replies and drafts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
