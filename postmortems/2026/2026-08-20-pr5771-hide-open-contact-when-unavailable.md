---
pr: 5771
title: "fix(crm): hide Open contact when unavailable"
date: 2026-08-20
area: "crm"
crates:
  - "crm"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/core/component/UserTooltip.test.tsx"
  - "apps/web/src/lib/core/component/UserTooltip.tsx"
  - "apps/web/src/lib/queries/crm/contacts.ts"
  - "apps/web/src/lib/queries/crm/keys.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/getContactByEmailResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/getContactByEmailResponseContact.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/crm/src/inbound/axum_router/get_contact_by_email.rs"
  - "crates/crm/src/inbound/axum_router/mod.rs"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm/namespace.ts"
severity: user-facing
source: enriched
---

# fix(crm): hide Open contact when unavailable

[#5771](https://github.com/macro-inc/macro/pull/5771), merged 2026-08-20.

## Symptom

A user tooltip could offer “Open contact” for an email with no matching team contact, and clicking it logged a 404.

## Root cause

In `UserTooltip.tsx`, the action was shown before resolving the contact. The contact lookup endpoint treated an absent contact as an error.

## Fix

Resolve the contact in the button's local Suspense boundary and render the action only when CRM is enabled and there is a matching contact. Return an optional contact from `get_contact_by_email.rs` and update the client and SDK types.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/lib/core/component/UserTooltip.test.tsx` for action visibility.

## Prior art

None found.
