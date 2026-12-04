---
pr: 10957
title: "fix(bots): refuse to mint bot tokens or API keys for an agent's program"
date: 2026-11-17
area: "bots"
crates:
  - "bots"
  - "code_execution"
  - "macro_authorization"
  - "sdk"
  - "user_api_key"
paths:
  - "crates/bots/AGENTS.md"
  - "crates/bots/src/inbound/axum_router.rs"
  - "crates/bots/src/inbound/axum_router/tests.rs"
  - "crates/bots/src/inbound/channel_webhook_router.rs"
  - "crates/bots/src/inbound/channel_webhook_router/tests.rs"
  - "crates/code_execution/AGENTS.md"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/user_api_key/AGENTS.md"
  - "crates/user_api_key/src/domain/models.rs"
  - "crates/user_api_key/src/inbound/axum_router.rs"
  - "docs/guides/bots.md"
  - "packages/sdk/README.md"
  - "packages/sdk/src/entities/api-keys/namespace.ts"
  - "packages/sdk/src/entities/bots/bot.ts"
severity: user-facing
source: backfilled
---

# fix(bots): refuse to mint bot tokens or API keys for an agent's program

[#10957](https://github.com/macro-inc/macro/pull/10957), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A code-mode program could call `Bot.createToken()`, `macro.apiKeys.create()` or `POST /channels/{id}/bots/scoped` and return the raw secret. That secret then reaches the model and the transcript. The `botCredential` card exists so the user mints the token and the model never sees it. An SDK-side wrapper would not hold, because the program's credential can reach the endpoint directly.

## Fix

- The routes use `macro_authorization::is_program_run` (#10941). It counts a request as a program's when the credential signs an `agent_id` or a routine run, or carries `x-macro-code-execution`.
  - Owner-identity routine runs sign no agent, which is why the routine claim counts separately.
  - Session runs, public MCP, in-app chat code mode and the MCP OAuth broker all sign an `agent_id`.
  - Re-minting through `/jwt/macro_api_token` keeps both claims.
- `POST /bots/{id}/tokens`, `POST /channels/{id}/bots/scoped` and `POST /user-api-keys` return 403 for such requests and log one structured warning.
  - The bot-token refusal tells the model to present a `botCredential` card in an agent session, or to send the user to bot settings.
  - The API key route is included because a key is a full account credential that carries no agent claim. Without it, a program could mint a key and use that key to mint the bot token.
- A person's own session or API key, and agent accounts using their own key, work as before.
- SDK doc comments, the SDK README, the bots guide and the `AGENTS.md` notes say so. `code_execution`'s note no longer calls the header the only mark of a public MCP run.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/bots/src/inbound/axum_router/tests.rs`
- `crates/bots/src/inbound/channel_webhook_router/tests.rs`

## Prior art

_not recorded_
