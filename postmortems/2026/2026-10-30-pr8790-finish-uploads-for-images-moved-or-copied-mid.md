---
pr: 8790
title: "fix(editor): finish uploads for images moved or copied mid-upload"
date: 2026-10-30
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/pasted-inline-image.test.ts"
  - "apps/web/src/features/email-compose/views/compose-toolbar-image.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(editor): finish uploads for images moved or copied mid-upload

[#8790](https://github.com/macro-inc/macro/pull/8790), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Outlook QA found that a pasted inline image could not be sent. Compose refused with "Wait for images and videos to finish uploading, or remove them." after the upload had finished. The media plugin bound an upload to the node key that started it, in one editor. A node cut and pasted in the body, copied into a remounted body, or restored by undo kept its `blob:` URL, so the send gate stayed blocked. When a shared upload failed, only the first image heard about it. QA also asked for a toolbar way to insert an inline image.

## Fix

```
paste -> INSERT_MEDIA_COMMAND -> uploadsByLocalUrl[blob url] = upload
                                          |
created image/video node, any editor -----+  (local, and its URL has an upload)
        |
        v
await upload -> static file id, or FAILURE
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/pasted-inline-image.test.ts`
- `apps/web/src/features/email-compose/views/compose-toolbar-image.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.test.ts`

## Prior art

_not recorded_
