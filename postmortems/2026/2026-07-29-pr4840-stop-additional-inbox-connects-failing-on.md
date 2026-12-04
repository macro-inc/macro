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
source: backfilled
---

# fix(email): stop additional-inbox connects failing on backfill rate limit

[#4840](https://github.com/macro-inc/macro/pull/4840), merged 2026-07-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Drops the connect-time backfill rate limit that silently 429'd a paying user's 4th Gmail inbox at `/email/init` (Gmail quota is already guarded by the worker-side limiter, and the `@macro.com` exemption hid it from internal testing). Also cleans up the `in_progress_user_link` row on failed init so failures stop counting toward the start cap, bumps that cap 5→6, and surfaces the real rate-limit/declined-scope errors client-side instead of generic toasts.

NOTE: gonna wait until we have a local testing mechanism setup before merging

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
