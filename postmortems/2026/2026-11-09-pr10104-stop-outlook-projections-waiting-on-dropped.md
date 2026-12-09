---
pr: 10104
title: "fix(email): stop Outlook projections waiting on dropped upload claims"
date: 2026-11-09
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
  - "models_email"
paths:
  - ".sqlx/query-38c8173d4560a732adab8015bfe9c20e9de0123a893a533dc128812a0c07ce25.json"
  - ".sqlx/query-8976f3104a963720af7dc9b2487d5c40c8f601d0ba6d5af3fb39d6537d3fd696.json"
  - ".sqlx/query-e44dde62eb784c276594bf82be1200455a3ac03ce1b515841dfe1d6e973683b9.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/fixtures/upload_claim_tests.sql"
  - "crates/email_db_client/src/attachments/provider/upload.rs"
  - "crates/email_db_client/src/attachments/provider/upload/test.rs"
  - "crates/models_email/src/email/service/attachment.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop Outlook projections waiting on dropped upload claims

[#10104](https://github.com/macro-inc/macro/pull/10104), merged 2026-11-09.

## Symptom

Outlook projection repeatedly deferred attachment effects without uploading the attachment or reporting its cause.

## Root cause

The claim queries set `upload_claimed_at` before an inner sender join discarded sender-less draft rows.

## Fix

Use a left join and optional sender in the attachment upload queries so claimed rows are returned. Carry `EffectFailure` through projection telemetry with the effect and opaque attachment ID.

## How it was found

Projection logs showed repeated effect deferrals and backoff without corresponding uploads.

## Prevention

The mailbox projection tests add `effect_deferrals_name_the_effect_and_its_attachment`.

## Prior art

None found.
