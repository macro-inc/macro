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
source: backfilled
---

# fix(crm): hide Open contact when unavailable

[#5771](https://github.com/macro-inc/macro/pull/5771), merged 2026-08-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

**Open contact** now appears only when CRM is enabled and the hovered email resolves to an existing team contact.

The lookup stays inside the button’s local `Suspense`, and a missing contact returns `{ contact: null }` instead of logging a 404.

[Demo](/opt/cursor/artifacts/open_contact_existing_contact_only.mp4)


<div><a href="https://cursor.com/agents/bc-2367abc8-7765-4f96-bccb-370ba9c63dd2?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2367abc8-7765-4f96-bccb-370ba9c63dd2&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/UserTooltip.test.tsx`

## Prior art

_not recorded_
