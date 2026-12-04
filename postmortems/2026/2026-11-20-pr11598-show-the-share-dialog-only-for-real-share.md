---
pr: 11598
title: "fix(email): show the share dialog only for real share conflicts"
date: 2026-11-20
area: "email"
crates:
  - "email_service"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/link-outcome.ts"
  - "apps/web/src/lib/core/email-link/native-link.test.ts"
  - "apps/web/src/lib/service-clients/service-email/client.test.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initConflictResponse.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initConflictResponseOneOf.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initConflictResponseOneOfCode.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initConflictResponseOneOfFive.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initConflictResponseOneOfFiveCode.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initConflictResponseOneOfThree.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initConflictResponseOneOfThreeCode.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/tests/email-e2e/connect-more.spec.ts"
  - "apps/web/tests/email-e2e/full-stack-connect.spec.ts"
  - "apps/web/tests/email-e2e/ledger/full-stack-only.tsv"
  - "apps/web/tests/email-e2e/ledger/manifest/settings.ts"
  - "apps/web/tests/email-e2e/ways-compose3-inbox.spec.ts"
  - "packages/sdk/generated/email/index.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/init.rs"
  - "services/email_service/src/api/email/init/test.rs"
  - "services/email_service/src/api/swagger.rs"
severity: user-facing
source: backfilled
---

# fix(email): show the share dialog only for real share conflicts

[#11598](https://github.com/macro-inc/macro/pull/11598), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

`POST /email/init` answers three different outcomes with a 409:

- **A mailbox another Macro user already connected.** Both providers return a JSON body with the mailbox and its owner.
- **`IdentityConflict`.** An Outlook address Macro already syncs from a different Microsoft mailbox.
- **`Changed`.** An inbox that changed while it was being connected.

The last two went out as plain text, and the web client read every 409 from this route as a sharing conflict. An Outlook connection that hit either one opened "Share this inbox?" with no address and no owner. Its Share inbox button then re-posted with `force_share=true`, which can resolve neither conflict.

## Fix

- **Every 409 from `/email/init` has a JSON body tagged by `code`** (`InitConflictResponse`):
  - `SHARED_INBOX_CONFLICT` keeps `email_address`, `existing_owner_email` and `existing_link_id` at the top level, as before.
  - `INBOX_IDENTITY_CONFLICT` and `INBOX_CHANGED` carry a `message`.
- **The OpenAPI spec declares that union.** The generated web and SDK types no longer claim that every 409 carries share fields. The SDK's `SharedInboxConflictResponse` type is replaced by `InitConflictResponse`; the SDK skips this route, so no SDK call changes.
- **The web client opens the share dialog only for `SHARED_INBOX_CONFLICT`.** It also opens it for an uncoded body with `email_address`, which is what a server deployed before this change sends.
  - An identity conflict shows "This address is connected through a different Microsoft account". The domain raises it for the user's own inbox too, so the toast names the Microsoft account rather than another person.
  - A changed inbox shows "Something changed, try again".
  - Any other 409 shows the existing "Failed to add inbox".
  - This applies on the web callback page and on the native completion path. Analytics get the outcomes `identity_conflict` and `changed`.
- **The email e2e suite covers both providers.**
  - It connects an Outlook inbox a teammate already has through Microsoft's consent page on the per-test stack. The dialog names the inbox and its owner, and Share inbox shares it.
  - An Outlook identity conflict shows its toast and no dialog.
  - The Gmail and full-stack share tests now check that the dialog names the inbox and its owner, which a blank dialog would fail.
  - The ledger lists the two new toasts.
  - F-005 on Outlook leaves `full-stack-only.tsv`, since the per-test stack now covers it. I removed that one line, which is the line the coverage job asks to drop, instead of re-recording the file from both tiers.
- **The email service's AGENTS.md** states that every `/email/init` 409 is a coded `InitConflictResponse`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/EmailAuth.test.tsx`
- `apps/web/src/lib/core/email-link/native-link.test.ts`
- `apps/web/src/lib/service-clients/service-email/client.test.ts`
- `apps/web/tests/email-e2e/connect-more.spec.ts`
- `apps/web/tests/email-e2e/full-stack-connect.spec.ts`
- `apps/web/tests/email-e2e/ledger/full-stack-only.tsv`
- `apps/web/tests/email-e2e/ledger/manifest/settings.ts`
- `apps/web/tests/email-e2e/ways-compose3-inbox.spec.ts`

## Prior art

_not recorded_
