---
pr: 666
title: "fix (chat): auto attachments fix channels, images, projects"
date: 2025-12-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/AIChatEmptyState.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/AI/signal/tabAttachments.ts"
severity: user-facing
source: enriched
---

# fix (chat): auto attachments fix channels, images, projects

[#666](https://github.com/macro-inc/macro/pull/666), merged 2025-12-16.

## Symptom

Chat's automatic attachments could be wrong for open images or projects, and closing a tab could leave its attachment behind.

## Root cause

The converter in `tabAttachments.ts` treated history entries as documents, emitted image-specific attachment metadata, and lacked project handling. `useChatInput.tsx` compared and removed attachments by tab ID.

## Fix

The converter uses typed history entries, emits document metadata for image files, and handles project attachments. The composer compares and removes previous automatic attachments by `attachmentId`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#624](https://github.com/macro-inc/macro/pull/624): previously changed chat's automatic tab attachments.
