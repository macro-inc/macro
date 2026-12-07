---
pr: 624
title: "fix(ai): auto attachments"
date: 2025-12-15
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ActiveTabAttachment.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/AI/signal/tabAttachments.ts"
severity: user-facing
source: enriched
---

# fix(ai): auto attachments

[#624](https://github.com/macro-inc/macro/pull/624), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

The tab attachment control in `useChatInput.tsx` only attached all tabs on mount for a
new chat. Later attachment additions depended on the control's callbacks.

## Fix

`js/app/packages/core/component/AI/signal/tabAttachments.ts` exposes attachments derived
from open tabs. `useChatInput.tsx` removes the tab attachment control and synchronizes
those attachments as tabs open or close.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
