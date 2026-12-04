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
source: enriched
---

# fix(email): stop delegates tearing down the owner's inbox via DELETE/email/sync

[#8430](https://github.com/macro-inc/macro/pull/8430), merged 2026-10-22.

## Symptom

A delegated mailbox could be disconnected for its owner through the legacy sync-disable path.

## Root cause

The legacy handler initiated a full mailbox teardown without applying the ownership policy used by the link removal handler.

## Fix

`services/email_service/src/api/email/sync/disable.rs` delegates removal and error handling to the shared inbox lifecycle policy. Owners may disconnect the inbox, and ordinary delegates remove their own access. The client and SDK contract now reflect the endpoint's authorization outcomes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
