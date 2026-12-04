---
pr: 5711
title: "fix(email): sanitize locally-authored html bodies before storage"
date: 2026-08-18
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_service"
  - "email_utils"
  - "sdk"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/features/block-email/util/prepareEmailBody.ts"
  - "apps/web/src/lib/core/email/index.ts"
  - "apps/web/src/lib/core/email/parse-email-html.ts"
  - "apps/web/src/lib/core/email/tests/parse-email-html.test.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/apiDraftInput.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/apiDraftInputBodyHtml.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/email/src/domain/models/draft.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/draft/test.rs"
  - "crates/email/src/inbound/axum/api_types/draft.rs"
  - "crates/email_api_client/Cargo.toml"
  - "crates/email_api_client/src/outbound/gmail/convert/mod.rs"
  - "crates/email_api_client/src/outbound/gmail/convert/payload.rs"
  - "crates/email_api_client/src/outbound/gmail/mod.rs"
  - "crates/email_utils/Cargo.toml"
  - "crates/email_utils/src/lib.rs"
  - "crates/email_utils/src/sanitizer.rs"
  - "crates/email_utils/src/sanitizer/test.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "services/email_service/src/api/email/settings/patch.rs"
severity: user-facing
source: backfilled
---

# fix(email): sanitize locally-authored html bodies before storage

[#5711](https://github.com/macro-inc/macro/pull/5711), merged 2026-08-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/email/tests/parse-email-html.test.ts`

## Prior art

_not recorded_
