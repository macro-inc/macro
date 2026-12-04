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
source: backfilled
---

# fix(email): show dropped images and videos inline in compose

[#6937](https://github.com/macro-inc/macro/pull/6937), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Dropping an image onto the new-email composer turned it into an attachment chip that couldn't be opened, while paste and the reply composer already put images inline. The compose body now inserts dropped images inline at the drop point (same path as paste) and keeps other files and folders as attachments.

Videos are the exception in both composers: the backend sanitizer and mail clients drop `<video>`, so an inline video never reached recipients (the sent HTML had an empty `<div>` in its place). Dropped or pasted videos now become regular attachments, the way Mimestream sends them. Image and video attachment chips added in the current session open in the channel media viewer when clicked. Chips restored from a saved draft or forwarded from another message stay unclickable, since the client only has an S3 key or provider id for them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
