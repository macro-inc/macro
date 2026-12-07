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
source: enriched
---

# fix(email): sanitize locally-authored html bodies before storage

[#5711](https://github.com/macro-inc/macro/pull/5711), merged 2026-08-18.

## Symptom

Locally authored email HTML could expose recipients to active content when they viewed a thread.

## Root cause

The draft pipeline stored decoded HTML in `body_html_sanitized` without applying sanitization. The browser rendered that stored HTML in a shadow root, which provides styling isolation.

## Fix

The email draft service sanitizes locally authored HTML before persisting it, using the shared email sanitizer. The frontend also removes active content while parsing inert email HTML for display or quoting.

## How it was found

_not recorded_

## Prevention

`crates/email/src/domain/service/draft/test.rs`, `crates/email_utils/src/sanitizer/test.rs`, and `apps/web/src/lib/core/email/tests/parse-email-html.test.ts` cover sanitization in the draft pipeline, shared sanitizer, and frontend parser.

## Prior art

None found.
