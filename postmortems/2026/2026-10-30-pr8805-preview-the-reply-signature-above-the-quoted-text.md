---
pr: 8805
title: "fix(email-compose): preview the reply signature above the quoted text"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-compose/views/reply-signature-order.test.tsx"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): preview the reply signature above the quoted text

[#8805](https://github.com/macro-inc/macro/pull/8805), merged 2026-10-30.

## Symptom

The desktop reply or forward composer previewed the signature below the quote controls and attachments, while the sent email placed it above quoted content.

## Root cause

The desktop reply view mounted its signature preview later in the composer layout than the quote controls.

## Fix

Move the desktop reply signature preview above the quote controls and attachments. This aligns the preview with where the email send paths insert the signature.

## How it was found

_not recorded_

## Prevention

Add layout order coverage in `features/email-compose/views/reply-signature-order.test.tsx`.

## Prior art

None found.
