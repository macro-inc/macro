---
pr: 8001
title: "fix(cursor): accept grok_-prefixed Cursor API keys"
date: 2026-10-13
area: "cursor"
crates:
  - "authentication_service"
  - "cursor_api_key"
  - "cursor_cloud_agents"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "apps/web/src/features/settings/Harness.tsx"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/putCursorApiKeyRequest.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/cursor_api_key/src/cipher.rs"
  - "crates/cursor_api_key/src/cipher/test.rs"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/test.rs"
  - "crates/cursor_cloud_agents/src/bin/cursor_cloud_agents.rs"
  - "crates/cursor_cloud_agents/src/domain/slash_commands.rs"
  - "docs/CURSOR_AGENT_TRANSPORT.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/src/api/cursor_api_key/put_cursor_api_key.rs"
severity: user-facing
source: enriched
---

# fix(cursor): accept grok_-prefixed Cursor API keys

[#8001](https://github.com/macro-inc/macro/pull/8001), merged 2026-10-13.

## Symptom

The Cursor runtime settings rejected keys using the `grok_` prefix.

## Root cause

`Harness.tsx`, `CursorApiKey::parse`, and `CursorClient::new` each enforced only `crsr_`.

## Fix

The form, backend parser, and API client accept both prefixes. Validation still requires a complete key, and the form explains the accepted prefixes.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/Harness.test.tsx`, `crates/cursor_api_key/src/cipher/test.rs`, and `crates/cursor_cloud_agents/src/api/test.rs` cover acceptance and validation across the three paths.

## Prior art

None found.
