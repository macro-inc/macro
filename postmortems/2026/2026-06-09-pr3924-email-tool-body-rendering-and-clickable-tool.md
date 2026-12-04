---
pr: 3924
title: "fix(ai): email tool body rendering and clickable tool previews"
date: 2026-06-09
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/CreateDocument.tsx"
  - "js/app/packages/core/component/AI/component/tool/ReadChat.tsx"
  - "js/app/packages/core/component/AI/component/tool/ReadContent.tsx"
  - "js/app/packages/core/component/AI/component/tool/ReadMetadata.tsx"
  - "js/app/packages/core/component/AI/component/tool/SendEmail.tsx"
  - "js/app/packages/core/component/AI/component/tool/Tool.tsx"
  - "js/app/packages/core/component/AI/component/tool/email/ChatCompose.tsx"
severity: user-facing
source: enriched
---

# fix(ai): email tool body rendering and clickable tool previews

[#3924](https://github.com/macro-inc/macro/pull/3924), merged 2026-06-09.

## Symptom

Email tool drafts and sent messages could display garbled body text. Sent body text was not selectable, and tool card entity references were not clickable.

## Root cause

In `tool/email/ChatCompose.tsx`, the compose tool supplied the encoded body as initial Markdown and overlaid the read-only body. Tool card components used `InlineItemPreview`.

## Fix

Decode base64url HTML before initializing the body and remove the click shield for sent emails. Use `ItemPreview` in the create, read, and send tool cards so their references can be opened or hovered.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2432](https://github.com/macro-inc/macro/pull/2432): Changed the AI email send flow to use HTML bodies.
