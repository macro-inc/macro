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
source: enriched
---

# fix(bots): refuse to mint bot tokens or API keys for an agent's program

[#10957](https://github.com/macro-inc/macro/pull/10957), merged 2026-11-17.

## Symptom

An agent program could receive a newly minted credential in its tool result, exposing it
to the model and transcript.

## Root cause

Credential creation routes did not reject agent program requests before returning the
secret.

## Fix

`crates/bots/src/inbound/axum_router.rs`, `channel_webhook_router.rs`, and
`crates/user_api_key/src/inbound/axum_router.rs` apply the shared program-run check
before minting. A rejected bot token request directs the caller to a user-controlled
credential flow.

## How it was found

_not recorded_

## Prevention

`crates/bots/src/inbound/axum_router/tests.rs` and `channel_webhook_router/tests.rs`
cover program requests receiving HTTP 403.

## Prior art

- [#10941](https://github.com/macro-inc/macro/pull/10941): Adds the shared program-run classification used for restricted routes.
- [#5867](https://github.com/macro-inc/macro/pull/5867): Adds user-triggered credential minting.
