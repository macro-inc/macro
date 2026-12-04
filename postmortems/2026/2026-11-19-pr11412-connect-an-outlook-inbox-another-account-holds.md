---
pr: 11412
title: "fix(email): connect an Outlook inbox another account holds without a 503"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_service"
  - "web"
paths:
  - ".sqlx/query-156920f0d3cc37e6d9514cbea8ba127de80aa7bbb8ba3ef9f42f8b9372b444bc.json"
  - ".sqlx/query-8b582bb339f64b0bffc9a93bcc7026e2e58cf6b86e3ca2af93cf0f1519a1d3e3.json"
  - ".sqlx/query-ddd70fd42035257a1c92bebc87c30c1cf3e8c430504de3f1aab4ae0a3950b909.json"
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/native-link.test.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/initialization.rs"
  - "crates/email/src/domain/mailbox/initialization/test.rs"
  - "services/email_service/src/api/email/init.rs"
  - "services/email_service/src/api/email/init/test.rs"
  - "services/email_service/src/outbound/mailbox_init.rs"
  - "services/email_service/src/outbound/mailbox_init/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): connect an Outlook inbox another account holds without a 503

[#11412](https://github.com/macro-inc/macro/pull/11412), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Adding an Outlook inbox that another Macro account already holds always asked
"Share this inbox?", and confirming failed with a 503 ("Failed to add inbox")
in two cases, on every retry:

- **The connecting account is the address's own.** An account adds mailbox X
  as an additional inbox; later X gets its own account, signs in, and adds X.
  Sharing (Promote) mints a shared-mailbox user for X's address, which collides
  with X's account (`macro_user_email_key`).
- **The holder's account was deleted.** Account deletion removes the profile
  at once and the inbox only later, asynchronously. In between, the conflict
  lookup still matched the leftover link, the app offered to share it, and
  Promote's `"organizationId"` read of the deleted owner hit `RowNotFound`.

## Fix

The Gmail connect path already treats a matching link as a conflict only when
the address has no account. Outlook now decides the same way, ahead of the
share prompt, for a link with the same Microsoft mailbox identity:

```
link being disconnected or purged    -> INBOX_BEING_REMOVED (400, coded)
actor owns it / has access           -> Reconnect        (unchanged)
owner's account is gone              -> Rehome to the address's account, else the actor
owner is the address's account       -> Delegate         (unchanged)
the address has an account           -> Rehome to that account
otherwise                            -> share prompt, then Promote (unchanged)
```

`Rehome` is Promote's re-home onto an account that already exists instead of a
minted mailbox user: the link keeps its id and its one synced copy, its
`macro_id` moves, the new owner's grant and custodian row are written as on any
connect, sync restarts in a new generation (as Promote does), and a previous
owner who still has an account keeps an access edge. Outlook cannot copy
Gmail's outcome literally (a second link of the same mailbox for the address's
account) because `email_links_outlook_identity` allows one link per Microsoft
mailbox; the previous owner keeping access is the parity part.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/EmailAuth.test.tsx`
- `apps/web/src/lib/core/email-link/native-link.test.ts`

## Prior art

_not recorded_
