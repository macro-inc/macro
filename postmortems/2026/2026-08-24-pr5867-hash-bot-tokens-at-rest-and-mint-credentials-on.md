---
pr: 5867
title: "fix(bots): hash bot tokens at rest and mint credentials on click"
date: 2026-08-24
area: "bots"
crates:
  - "bot_token"
  - "bots"
  - "docs"
  - "integration_tests"
  - "local_e2e"
  - "macro_authorization"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-33d640ec17b5f3daff76c169a999c7347151ce6a8bed1faa103c27a490a110d6.json"
  - ".sqlx/query-584398bb57affbb8adcaa431416ac2564922f6f3ef51a005404a6d69f97146e1.json"
  - ".sqlx/query-731fe962bc2376292a2c6ab2dbbb6ea1500ea4a8e3222fb8a60c47fb8e88a89e.json"
  - ".sqlx/query-856b67c520a563f550f1059b9ab0a32a7a97a24f6ce0925c6d2541381a0074d7.json"
  - ".sqlx/query-dcf19b1a30385a18a23d0fa7d4d724d755c0a3353480bcbe573a3f867cf24091.json"
  - ".sqlx/query-e0946fb090947f744277ff91e170617be8aed2673e1468589afa64f80c838f4e.json"
  - ".sqlx/query-f07c7c14b06831f213fd48fd34dcb05b3fae3ced5e464d75cab227bcc4db6835.json"
  - "Cargo.lock"
  - "Cargo.toml"
  - "apps/docs/AI/mcp/tools/create-bot.mdx"
  - "apps/docs/AI/mcp/tools/get-bot-webhooks.mdx"
  - "apps/docs/AI/mcp/tools/issue-bot-credential.mdx"
  - "apps/web/src/features/channel/Bots/CreateBotTokenDialog.tsx"
  - "apps/web/src/features/channel/Bots/MintCredential.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Bots.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/botToken.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/bot_token/Cargo.toml"
  - "crates/bot_token/src/lib.rs"
  - "crates/bot_token/src/test.rs"
  - "crates/bots/Cargo.toml"
  - "crates/bots/src/domain/models.rs"
  - "crates/bots/src/domain/ports.rs"
  - "crates/bots/src/domain/service.rs"
  - "crates/bots/src/inbound/channel_webhook_router/tests.rs"
  - "crates/bots/src/inbound/toolset/create_bot.rs"
  - "crates/bots/src/inbound/toolset/get_bot_webhooks.rs"
  - "crates/bots/src/inbound/toolset/issue_bot_credential.rs"
  - "crates/bots/src/inbound/toolset/test.rs"
  - "crates/bots/src/inbound/toolset/types.rs"
  - "crates/bots/src/outbound/pg_bots_repo.rs"
  - "crates/bots/src/outbound/pg_bots_repo/tests.rs"
  - "crates/integration_tests/local_e2e/Cargo.toml"
  - "crates/integration_tests/local_e2e/tests/bot_entity_access.rs"
  - "crates/macro_authorization/Cargo.toml"
  - "crates/macro_authorization/src/outbound/pg_bot_authorization.rs"
  - "crates/macro_authorization/src/outbound/pg_bot_authorization/test.rs"
  - "crates/macro_db_client/migrations/20260822144719_hash_bot_tokens.sql"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(bots): hash bot tokens at rest and mint credentials on click

[#5867](https://github.com/macro-inc/macro/pull/5867), merged 2026-08-24.

## Symptom

Bot credentials could appear in AI tool responses and were stored in plaintext at rest.

## Root cause

Tool handlers returned the same bearer secret as the HTTP mint path, and `bot_tokens` persisted the raw credential.

## Fix

Keep tool results free of bearer secrets and mint through the HTTP endpoint when the UI needs a new credential. Store the SHA-256 digest and display prefix in `bot_tokens`. Share token hashing between minting and lookup through `crates/bot_token`.

## How it was found

_not recorded_

## Prevention

Add digest tests in `crates/bot_token/src/test.rs` and update bot tool, repository, and authorization tests for the credential handling and output changes.

## Prior art

None found.
