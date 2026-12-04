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
source: backfilled
---

# fix(ai): email tool body rendering and clickable tool previews

[#3924](https://github.com/macro-inc/macro/pull/3924), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Decode base64url-encoded HTML email bodies before rendering in the chat compose tool, fixing garbled characters in edited drafts and the sent email view
- Stop rendering the read-only click-shield overlay for sent emails so the rendered body is selectable and interactive
- Replace InlineItemPreview with ItemPreview in the CreateDocument, ReadMetadata, ReadChat, ReadContent, and SendEmail tool cards so entity previews are clickable and show hover previews
- Remove the ring border from those tool card previews

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
