---
pr: 8035
title: "fix(email): link inline images when forwarding or quoting"
date: 2026-10-14
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/forwarded-attachments.test.ts"
  - "apps/web/src/features/email-compose/core/forwarded-attachments.ts"
  - "apps/web/src/features/email-compose/primitives/email-form-state.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/features/email-message/core/inline-images.ts"
  - "apps/web/src/features/email-message/image-adapter.ts"
  - "apps/web/src/features/email-message/views/email-message.tsx"
severity: user-facing
source: backfilled
---

# fix(email): link inline images when forwarding or quoting

[#8035](https://github.com/macro-inc/macro/pull/8035), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When the composer builds a quote (the forward embed, a quoted reply, or the quote appended at send time), each `cid:` image whose attachment has a static-file copy now points at that copy's public URL (`staticFileReferenceEndpoint`). That's the same copy the message view already uses to resolve `cid:` images, and it matches how the composer already sends images: inserted images go out as static-file links, and remote images in received mail are rehosted there before they're quoted. The images also render in the composer now; before, the forward preview showed them broken.

Content-ID parsing (`normalizeContentId`, `inlineContentIds`, `staticFileIdsByContentId`) moved into `email-message/core/inline-images.ts`, so the message view, its `cid:` resolver and the composer all use the same rules.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/core/forwarded-attachments.test.ts`
- `apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts`

## Prior art

_not recorded_
