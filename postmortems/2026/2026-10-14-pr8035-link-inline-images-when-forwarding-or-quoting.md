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
source: enriched
---

# fix(email): link inline images when forwarding or quoting

[#8035](https://github.com/macro-inc/macro/pull/8035), merged 2026-10-14.

## Symptom

Inline images appeared broken in forwarded email and quoted message previews.

## Root cause

The composer copied original `cid:` references without the MIME parts they referred to, and removed all attachments with a Content-ID from forwarded attachments.

## Fix

`prepare-email-body.ts` rewrites matching quoted inline image references to the corresponding static file URLs using shared parsing from `email-message/core/inline-images.ts`. `forwarded-attachments.ts` keeps an attachment when it was not rendered through a rewritten reference.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts` adds coverage for rewriting quoted inline image references.

## Prior art

None found.
