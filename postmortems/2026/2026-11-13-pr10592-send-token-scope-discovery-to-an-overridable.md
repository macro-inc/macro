---
pr: 10592
title: "fix(email): send token-scope discovery to an overridable token-info URL"
date: 2026-11-13
area: "email"
crates:
  - "email_service"
  - "gmail_emulator"
  - "macro_service_urls"
paths:
  - ".agents/rules/config-and-service-urls.md"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/macro_service_urls/src/lib.rs"
  - "crates/macro_service_urls/src/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/outbound/inbox_connection/provider.rs"
  - "services/email_service/src/outbound/inbox_connection/provider/token_scopes.rs"
  - "services/email_service/src/outbound/inbox_connection/provider/token_scopes/test.rs"
severity: user-facing
source: enriched
---

# fix(email): send token-scope discovery to an overridable token-info URL

[#10592](https://github.com/macro-inc/macro/pull/10592), merged 2026-11-13.

## Symptom

An inbox connected through provider login against the emulator could lack a recorded calendar grant and never sync calendar events.

## Root cause

`token_scopes.rs` sent token scope discovery to a fixed provider URL, which rejected the emulator-issued token.

## Fix

Use `GoogleOauthTokenInfoUrl` so the local stack's configured override reaches the emulator. Other environments use the provider endpoint by default.

## How it was found

_not recorded_

## Prevention

Added URL and discovery coverage in `macro_service_urls/src/test.rs` and `email_service/src/outbound/inbox_connection/provider/token_scopes/test.rs`.

## Prior art

None found.
