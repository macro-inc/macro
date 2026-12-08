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
source: enriched
---

# fix(sharing): remove paperclip from share composers

[#9279](https://github.com/macro-inc/macro/pull/9279), merged 2026-11-02.

## Symptom

The Share dialog displayed a paperclip beside its optional message.

## Root cause

`ForwardMessageComposer.tsx` rendered `Input.AttachFilesAction` for the shared composer.

## Fix

The Share composer removes the attach action from its layout for desktop and mobile. Existing paste and drop handlers still accept images for the optional message.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/images.browser.e2e.ts` exercises attachments through clipboard paste and drops.

## Prior art

None found.
