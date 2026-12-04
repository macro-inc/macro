---
pr: 9279
title: "fix(sharing): remove paperclip from share composers"
date: 2026-11-02
area: "sharing"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/ForwardMessageComposer.tsx"
  - "apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/README.md"
  - "apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/images.browser.e2e.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/media/share-images/desktop.png"
  - "docs/agent-guide/media/share-images/mobile.png"
severity: user-facing
source: backfilled
---

# fix(sharing): remove paperclip from share composers

[#9279](https://github.com/macro-inc/macro/pull/9279), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

The Share dialog does not need a paperclip action beside its optional message. Images should remain attachable by pasting them into the message.

## Fix

- Remove the paperclip from the shared Share composer on desktop and mobile for every entity type.
- Preserve image paste, file drop, upload guards, attachment previews, and removal.
- Adapt existing upload tests to use clipboard paste and update the sharing guides.

Composer fixture screenshots: [desktop](https://github.com/macro-inc/macro/blob/gab/agent-share-attachment-button/docs/agent-guide/media/share-images/desktop.png) · [phone](https://github.com/macro-inc/macro/blob/gab/agent-share-attachment-button/docs/agent-guide/media/share-images/mobile.png).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/README.md`
- `apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/images.browser.e2e.ts`

## Prior art

_not recorded_
