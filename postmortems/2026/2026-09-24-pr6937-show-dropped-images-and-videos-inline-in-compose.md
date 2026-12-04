---
pr: 6937
title: "fix(email): show dropped images and videos inline in compose"
date: 2026-09-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/attachment-viewer.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/context/editor-capabilities.ts"
  - "apps/web/src/features/email-compose/editor-adapter.ts"
  - "apps/web/src/features/email-compose/views/compose-body.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/fileUploadUtils.ts"
  - "apps/web/src/lib/core/directive/fileFolderDrop.ts"
severity: user-facing
source: enriched
---

# fix(email): show dropped images and videos inline in compose

[#6937](https://github.com/macro-inc/macro/pull/6937), merged 2026-09-24.

## Symptom

Dropping an image in a new email made an attachment chip instead of inserting it into the body. Inline videos could disappear in sent email.

## Root cause

The new compose drop handler only read files as attachments. The inline uploader could also insert video markup that email sanitization removes.

## Fix

Send dropped images through the editor insertion path in `compose-body.tsx`. Divert videos to attachments for compose and replies, and add an attachment viewer for local image and video files.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
