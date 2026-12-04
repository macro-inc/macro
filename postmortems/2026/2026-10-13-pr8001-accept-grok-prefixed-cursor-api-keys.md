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
source: backfilled
---

# fix(cursor): accept grok_-prefixed Cursor API keys

[#8001](https://github.com/macro-inc/macro/pull/8001), merged 2026-10-13.

## Symptom

Cursor now mints API keys that start with `grok_`. When you paste one into **Settings → Runtimes → Cursor**, Macro rejects it with "Cursor API keys start with crsr_". The prefix was hard-coded in three places:

- the web form (`Harness.tsx`), which refused the key before sending it
- `CursorApiKey::parse` in `cursor_api_key`, which the auth service uses to store a key and the agent harness uses to read it back after decryption
- `CursorClient::new` in `cursor_cloud_agents`, which builds the client for every Cursor session and the model list

Fixing only the web form would still leave the backend returning a 400 on save, and a stored `grok_` key would fail once it was decrypted.

## Root cause

_not recorded_

## Fix

- All three checks now accept `grok_` and `crsr_`. Keys minted with the older `crsr_` prefix keep working, including keys already stored.
- The backend parser still rejects a bare prefix (`grok_` with nothing after it) and lookalikes such as `abc_grok_abc`.
- The form's placeholder now shows `grok_…`, and the error toast names both prefixes.
- Updated the doc strings and `docs/CURSOR_AGENT_TRANSPORT.md` that mentioned `crsr_`. Then regenerated the auth-service OpenAPI types and the SDK, because the request field's description changed.

Saving a key still checks only its shape (that's unchanged). A key with the right prefix but a wrong secret is stored, and fails the first time Cursor is called.

## How it was found

_not recorded_

## Prevention

- `cargo test -p cursor_api_key -p cursor_cloud_agents` passed (20 + 235 tests). New cases: `grok_` keys parse and build a client, and a bare `grok_` / `abc_grok_abc` are rejected.
- `bun run test src/features/settings/Harness.test.tsx` passed (16 tests). The existing save test now uses a `grok_` key, and a new test checks that `crsr_` is still accepted.
- `just check` passed. `bun run check` (tsc + biome) passed for `apps/web`. Clippy with CI's flags passed for `cursor_api_key`, `cursor_cloud_agents`, and `authentication_service`.
- Browser check on the local stack, with the auth service rebuilt from this branch, at Settings → Runtimes:
  - An invalid key is still rejected, and the toast names both prefixes.
  - A `grok_…` key saves and the card shows Connected. "Could not load Cursor models" is expected because the key is fake.
  - After Disconnect, a `crsr_…` key also saves.

[Invalid key rejected with the updated message](https://cursor.com/agents/bc-b9b9e876-5a1f-443e-9ed6-9480c20bae42/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Finvalid_key_rejected_toast.webp)
[grok_ key saved, Cursor shows Connected](https://cursor.com/agents/bc-b9b9e876-5a1f-443e-9ed6-9480c20bae42/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgrok_key_saved_connected.webp)
[cursor_runtimes_accepts_grok_and_crsr_keys.mp4](https://cursor.com/agents/bc-b9b9e876-5a1f-443e-9ed6-9480c20bae42/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcursor_runtimes_accepts_grok_and_crsr_keys.mp4)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-b9b9e876-5a1f-443e-9ed6-9480c20bae42?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-b9b9e876-5a1f-443e-9ed6-9480c20bae42&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
