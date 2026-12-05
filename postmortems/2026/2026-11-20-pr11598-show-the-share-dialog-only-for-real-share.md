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
source: enriched
---

# fix(email): show the share dialog only for real share conflicts

[#11598](https://github.com/macro-inc/macro/pull/11598), merged 2026-11-20.

## Symptom

Some Outlook connection failures opened Share this inbox with neither an address nor an owner.

## Root cause

`POST /email/init` returned HTTP 409 for several outcomes. The client interpreted every 409 as a shared inbox conflict even when the server sent plain text for a different condition.

## Fix

The endpoint returns a tagged `InitConflictResponse` and declares the union in OpenAPI. `EmailAuth.tsx` and native link handling show sharing only for the shared inbox tag and present messages for identity or changed-inbox conflicts.

## How it was found

_not recorded_

## Prevention

`services/email_service/src/api/email/init/test.rs`, `apps/web/src/features/auth/EmailAuth.test.tsx`, and `apps/web/src/lib/core/email-link/native-link.test.ts` cover the distinct responses.

## Prior art

None found.
