---
pr: 11022
title: "fix(email): hide Macro's sign-in emails from an agent's program"
date: 2026-11-17
area: "email"
crates:
  - "code_execution"
  - "document_storage_service"
  - "email_service"
  - "macro_authorization"
  - "models_email"
paths:
  - "Cargo.lock"
  - "crates/code_execution/AGENTS.md"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/Cargo.toml"
  - "crates/macro_authorization/src/inbound.rs"
  - "crates/macro_authorization/src/inbound/axum.rs"
  - "crates/macro_authorization/src/inbound/axum/program_json.rs"
  - "crates/macro_authorization/src/inbound/axum/program_json/test.rs"
  - "crates/macro_authorization/src/lib.rs"
  - "crates/models_email/AGENTS.md"
  - "crates/models_email/Cargo.toml"
  - "crates/models_email/src/lib.rs"
  - "crates/models_email/src/sign_in_email.rs"
  - "crates/models_email/src/sign_in_email/test.rs"
  - "docs/architecture/email.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api.rs"
  - "services/email_service/src/api/email/messages/eml.rs"
  - "services/email_service/src/api/sign_in_email_test.rs"
severity: user-facing
source: backfilled
---

# fix(email): hide Macro's sign-in emails from an agent's program

[#11022](https://github.com/macro-inc/macro/pull/11022), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A code-mode program can read the user's inbox through the SDK. A Macro sign-in code or verification link read there would let it sign in as the user. #11015 refuses the sign-in itself to programs. This keeps the code out of programs' reads too, for a program credential used outside the sandbox. A person still reads these emails in full.

## Fix

- `models_email::sign_in_email` recognises Macro's own sign-in mail by sender. The senders are FusionAuth's `default-from-email` for each environment's stack and the local kickstart's `MAIL_FROM`. FusionAuth (passwordless codes, email verification) and the auth service (account-merge codes, verification links) send only auth mail from these addresses. Matching on sender is exact and survives template edits.
- The tests read the real config: the FusionAuth Pulumi stack's per-environment `default-from-email`, the kickstart's `MAIL_FROM`, and every template subject, rendered. A changed sender fails the tests instead of quietly un-redacting.
- `macro_authorization::rewrite_program_json` rewrites a JSON response only for a program's request.
  - A program here is a request with the code-mode header, or with a JWT signed for an agent or a routine run.
  - A request with no JWT is a person's, so it skips the second lookup.
  - The rewritten body has no `Content-Length` or `ETag`.
- The rewrite applies to every email-service response, and to the storage service's REST `/items` and `/search`. It replaces the subject, snippet, body, headers and search highlights of any message or thread from a sign-in sender, nested messages included. The raw EML route refuses such a message with 403.
- GraphQL (`/items/soup/graphql` and its websocket) refuses programs outright, because a query picks its own fields and aliases, so no rewrite can find the email. Nothing program-side calls these routes. I checked `packages/sdk`, `packages/code-mode-sdk`, the code-mode bootstrap (`crates/code_execution`), macrod (`crates/coding_agent_worker`), `services/mcp_service` and the MCP tools, `crates/agent_*`, muppet and the starter agent. The only reference is `agent_correlation`'s scope list. Only the web app uses GraphQL, with a person's session.

Red/green: `a_program_never_reads_a_sign_in_code` failed with a pass-through layer, because a program read the code. It passes with this change, and a person still reads the email.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/email_service/src/api/sign_in_email_test.rs`

## Prior art

_not recorded_
