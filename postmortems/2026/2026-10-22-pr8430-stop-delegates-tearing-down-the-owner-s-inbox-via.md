---
pr: 8430
title: "fix(email): stop delegates tearing down the owner's inbox via DELETE/email/sync"
date: 2026-10-22
area: "email"
crates:
  - "email_service"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-email/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "packages/sdk-docs/reference/generated/email/types.gen/type-aliases/DisableSyncData.md"
  - "packages/sdk-docs/reference/generated/email/types.gen/type-aliases/DisableSyncErrors.md"
  - "packages/sdk/generated/email/sdk.gen.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "services/email_service/src/api/email/sync/disable.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop delegates tearing down the owner's inbox via DELETE/email/sync

[#8430](https://github.com/macro-inc/macro/pull/8430), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`DELETE /email/sync` resolves its inbox through the link middleware, which accepts any inbox the caller can reach, including ones held through a `macro_user_links` delegation edge when `X-Email-Link-Id` names them. The handler then enqueued a full cascade teardown regardless of who the caller was, so a delegate could disconnect the owner's mailbox and purge its data.

`DELETE /email/links/{link_id}` already routes through `InboxLifecycleService::remove`, which disconnects for owners and only detaches ordinary delegates. Route the legacy sync endpoint through the same policy and error mapping, so both removal paths behave identically.

The endpoint now reports 403, 404 and 409 like its sibling; the generated web client, SDK spec, SDK code and SDK docs are refreshed to match.

Resolves the "legacy delegated-inbox deletion authorization finding" left as a follow-up on #7461.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
