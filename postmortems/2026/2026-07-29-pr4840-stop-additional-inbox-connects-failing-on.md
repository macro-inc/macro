---
pr: 4840
title: "fix(email): stop additional-inbox connects failing on backfill rate limit"
date: 2026-07-29
area: "email"
crates:
  - "email_db_client"
  - "email_service"
  - "web"
paths:
  - ".sqlx/query-2237ef2e86f1c48cef5ebd2fe896c84624135cd808de26975538992ca7d3b69f.json"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "crates/email_db_client/src/backfill/job/get.rs"
  - "crates/email_db_client/src/backfill/job/get/test.rs"
  - "services/email_service/src/api/email/init.rs"
  - "services/email_service/src/api/email/init/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop additional-inbox connects failing on backfill rate limit

[#4840](https://github.com/macro-inc/macro/pull/4840), merged 2026-07-29.

## Symptom

Adding a fourth Gmail inbox could return HTTP 429 and show a generic connection error.

## Root cause

The email initialization path applied a connect-time backfill rate limit. Failed initialization could also leave an in-progress link counting toward the start cap.

## Fix

Remove the connect-time backfill limiter in `services/email_service/src/api/email/init.rs`, clean up failed starts, and raise the start cap. Surface rate-limit and declined-access errors through `EmailAuth.tsx` and the email link client.

## How it was found

The PR body records an additional-inbox connection that returned HTTP 429.

## Prevention

Update backfill and initialization coverage in `crates/email_db_client/src/backfill/job/get/test.rs` and `services/email_service/src/api/email/init/test.rs`.

## Prior art

None found.
