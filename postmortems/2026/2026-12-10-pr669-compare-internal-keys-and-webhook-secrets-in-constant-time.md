---
pr: 669
title: "fix: compare internal keys and webhook secrets in constant time"
date: 2026-12-10
area: "repo"
crates:
  - "ai_editing_service"
  - "lexical_service"
  - "anthropic-status-bot"
  - "sdk"
paths:
  - "services/ai_editing_service/src/same-secret.ts"
  - "services/ai_editing_service/src/endpoints/traces.ts"
  - "services/ai_editing_service/src/endpoints/traces.test.ts"
  - "services/lexical_service/src/lib/same-secret.ts"
  - "services/lexical_service/src/lib/same-secret.test.ts"
  - "services/lexical_service/src/index.ts"
  - "services/bots_service/anthropic-status-bot/src/same-secret.ts"
  - "services/bots_service/anthropic-status-bot/src/index.ts"
  - "services/bots_service/anthropic-status-bot/test/webhook.test.ts"
  - "packages/sdk/src/events/verify.ts"
  - "packages/sdk/tests/events.test.ts"
  - "postmortems/2026/2026-12-10-pr669-compare-internal-keys-and-webhook-secrets-in-constant-time.md"
severity: user-facing
source: written
---

# fix: compare internal keys and webhook secrets in constant time

[#669](https://github.com/macro-inc/macro-internal/pull/669).

## Symptom

_not recorded_ (found by code reading; no failure observed).

## Root cause

Four TypeScript checks compared a presented secret with `===`/`!==`, whose
running time depends on how many leading characters match: the AI editing
service's trace gate (`x-internal-auth-key` and the trace admin bearer), the
lexical service's `x-internal-auth-key` middleware, the status bot's webhook
path secret, and the SDK's webhook signature check. The Rust services already
compare these in constant time.

## Fix

Each check now hashes both values with SHA-256 and compares the digests in
constant time (`node:crypto` `timingSafeEqual` in the AI editing and lexical
services; a Web Crypto digest and XOR fold in the status bot, which runs
without `nodejs_compat`). An empty configured secret still rejects every
request. The SDK verifies the presented HMAC with `crypto.subtle.verify`
instead of comparing hex strings.

## How it was found

Code reading while auditing internal-key checks across services.

## Prevention

Tests cover exact, prefix, extended and swapped keys for the trace gate, the
lexical middleware and the status bot, and a well-formed but wrong signature
for the SDK. No lint bans `===` on secrets yet.

## Prior art

- [#6205](https://github.com/macro-inc/macro/pull/6205): constant-time token comparison in the call, calendar webhook and sync services (Rust).
- [#6209](https://github.com/macro-inc/macro/pull/6209): the same, extended to sync-service auth.
