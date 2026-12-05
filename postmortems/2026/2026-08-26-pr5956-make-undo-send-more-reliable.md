---
pr: 5956
title: "fix(email): make undo send more reliable"
date: 2026-08-26
area: "email"
crates:
  - "email_service"
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/block-email/component/compose/Compose.tsx"
  - "apps/web/src/features/block-email/util/prepareEmailBody.test.ts"
  - "apps/web/src/features/block-email/util/prepareEmailBody.ts"
  - "apps/web/src/features/block-email/util/undoSendGuard.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "services/email_service/src/api/email/drafts/scheduled/remove.rs"
severity: user-facing
source: enriched
---

# fix(email): make undo send more reliable

[#5956](https://github.com/macro-inc/macro/pull/5956), merged 2026-08-26.

## Symptom

Undoing an email send could restore quoted send markup into the draft, fail for a secondary inbox, or show an error after a duplicate click.

## Root cause

The inline and standalone undo paths lacked a full pre-send snapshot and resolved the inbox from reactive state after navigating away. A separate Mark Done toast and repeated unschedule requests also interfered.

## Fix

Capture the inbox and clean draft state before send in `BaseInput.tsx` and `compose/Compose.tsx`. Restore and save the original draft after unscheduling, combine the undo behavior with silent Mark Done, and guard duplicate requests in `undoSendGuard.ts`.

## How it was found

_not recorded_

## Prevention

`block-email/util/prepareEmailBody.test.ts` covers the HTML preparation path added for draft restoration.

## Prior art

- [#5962](https://github.com/macro-inc/macro/pull/5962): Landed the Lexical import claim handling this change builds on.
