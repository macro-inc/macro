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
source: enriched
---

# fix(email): connect an Outlook inbox another account holds without a 503

[#11412](https://github.com/macro-inc/macro/pull/11412), merged 2026-11-19.

## Symptom

Connecting an Outlook inbox held by another account could repeatedly fail after the user confirmed sharing.

## Root cause

Promotion could collide with the connecting user's existing address. Conflict lookup could also select a leftover mailbox whose owner had already been deleted.

## Fix

The mailbox initialization path handles owner-address conflicts and refuses to connect to an inbox being removed. `EmailAuth.tsx` gives a retry-later message for the latter case.

## How it was found

_not recorded_

## Prevention

`crates/email/src/domain/mailbox/initialization/test.rs`, `services/email_service/src/api/email/init/test.rs`, and `apps/web/src/features/auth/EmailAuth.test.tsx` cover initialization and user feedback.

## Prior art

None found.
