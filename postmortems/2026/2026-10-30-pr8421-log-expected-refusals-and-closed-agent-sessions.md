---
pr: 8421
title: "fix(observability): log expected refusals and closed agent sessions below ERROR"
date: 2026-10-30
area: "observability"
crates:
  - "access_requests"
  - "agent_egress"
  - "authentication_service"
  - "crm"
  - "databases"
  - "document_storage_service"
  - "forms"
  - "messages"
  - "teams"
paths:
  - "crates/access_requests/src/domain/service.rs"
  - "crates/access_requests/src/inbound/axum_router.rs"
  - "crates/agent_egress/src/domain/service.rs"
  - "crates/agent_egress/src/inbound/axum_router.rs"
  - "crates/agent_egress/src/outbound/session_authority.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/inbound/axum_router/get_contact_by_email.rs"
  - "crates/databases/src/domain/service.rs"
  - "crates/databases/src/inbound/axum_router.rs"
  - "crates/databases/src/inbound/axum_router/saved_queries.rs"
  - "crates/forms/src/domain/service.rs"
  - "crates/forms/src/inbound/axum_router/responses.rs"
  - "crates/messages/src/domain/service.rs"
  - "crates/teams/src/domain/customer_repo.rs"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/outbound/customer_repo.rs"
  - "crates/teams/src/outbound/customer_repo/test.rs"
  - "services/authentication_service/src/api/link/gmail.rs"
  - "services/authentication_service/src/api/mobile_welcome_email.rs"
  - "services/document_storage_service/src/api/documents/get_document_processing_result.rs"
severity: user-facing
source: backfilled
---

# fix(observability): log expected refusals and closed agent sessions below ERROR

[#8421](https://github.com/macro-inc/macro/pull/8421), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Observability pass two found new sites that log expected conditions at ERROR, which [#7901](https://github.com/macro-inc/macro/pull/7901) didn't cover. The numbers are from Datadog, 7 days to 2026-10-21, all on prod clusters (`fusionauth-prod`, `cloud-storage-cluster-prod`).

**Auth and cloud-storage 4xx** ([auth logs](https://us5.datadoghq.com/logs?query=service%3A%28authentication-service%20OR%20cloud-storage-service%29%20status%3Aerror%20%28%22Please%20use%20your%20work%20email%22%20OR%20%22Subscription%20is%20not%20active%22%20OR%20%22does%20not%20have%20access%22%29&from_ts=1791934200000&to_ts=1792539000000&live=false), [cloud-storage logs](https://us5.datadoghq.com/logs?query=service%3Acloud-storage-service%20status%3Aerror%20%28%40error%3A%2Anot%5C%20found%2A%20OR%20%40error%3A%2Ano%5C%20response%5C%20to%5C%20this%5C%20form%2A%20OR%20%40error%3A%2Avalid%5C%20address%2A%29&from_ts=1791934200000&to_ts=1792539000000&live=false)):

| Site | Error | Count | Why it's expected |
| --- | --- | --- | --- |
| `mobile_welcome_email.rs:89` | "Please use your work email" | 1,172 | The caller entered a personal address |
| `teams` `customer_repo.rs:697` + `team_service.rs:952` | "Subscription is not active" | 581 + 98 | A free legacy team or non-premium user; callers already turned it back into "free" |
| `link/gmail.rs:127` | "a professional subscription is required to link an additional inbox" | 146 | A plan gate answered with 402 |
| `access_requests` handlers + domain | "Item or request was not found" | 383 + 383 | The item or request is gone |
| DSS `get_document_processing_result.rs:53` | `RowNotFound` | 255 | Not processed yet; the web client treats the 404 as a cache miss and starts preprocessing |
| `forms` `responses.rs:47` + `service.rs:362` | "you have no response to this form" | 230 + 230 | The caller hasn't answered the form |
| `messages` `get_thread`, `timeline_entries` | "message or parent not found" | 181 + 132 | Clients and agents read messages deleted under them |
| `databases` `get_database` domain + handler | "not found" | 180 + 6 | The caller can't see the database |
| `databases` saved query `get_query` domain + handler | "not found" | 69 + 69 | The query is gone, or the caller can't see its database |
| `crm` `get_contact_by_email` handler + domain | "email must be a valid address" | 155 + 106 | The caller passed something that isn't an email |

Entity access "User does not have access" is already at 0 ERROR after #7901, so it is unchanged here.

**Agent egress "session is no longer open"** ([logs](https://us5.datadoghq.com/logs?query=service%3Aagent-harness-service%20status%3Aerror%20%40error%3A%2Ano%5C%20longer%5C%20open%2A&from_ts=1791934200000&to_ts=1792539000000&live=false)). Each closed-session request logged at ERROR three times: from `service.rs:122` (2,337), from `session_authority.rs:46` (2,337, the same errors), and from a route handler. The handler counts were custom MCP 1,106, connected 410, Macro 393, and preview 3

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/8421)._

## Fix

- **Cloud storage.** Handler spans in `access_requests`, `forms`, `databases` (database and saved-query reads), and `crm` log refusals at INFO. Domain spans whose errors the handler already records drop to DEBUG. `get_database` stays at INFO because forms and agent tools call it without a span of their own. `messages` reads and CRM `get_contact_by_email` log by cause instead of using `err`: refusals at INFO, repository failures at ERROR. The CRM contact lookup handler logs an invalid team receipt at ERROR itself, because its span now records errors at DEBUG and `CrmError` responses don't log. Each crate's `IntoResponse` still logs internal failures at ERROR. DSS logs a missing processing result at INFO and other database errors at ERROR.
- **Auth.** The mobile welcome email and Gmail link handler spans log at INFO, and each `IntoResponse` now logs its internal failures at ERROR.
- **Teams.** `get_subscription_id_for_customer` returns `Option` instead of erroring with `SubscriptionNotActive`. It still prefers an active subscription and falls back to a trialing one. `backfill_legacy_team_subscription` returns `false` (a free team) when the owner has no Stripe customer or subscription, which removes the `_or_free` wrapper and the now-unused `CustomerError::NoStripeCustomerId`. Behavior matches `main`: a lapsed or cancelled team still gets `TeamNotPaying`. Stripe and storage failures still error, and tests pin that: a failed subscription listing stops invites before anything is sent, rolls back invite-accept and domain joins, and surfaces from `is_user_premium`.
- **Agent egress.** `EgressService::proxy` logs `SessionClosed` at INFO and every other refusal or failure at ERROR. `authorize` logs at DEBUG, because its only caller records the same error. Route handlers log at INFO: the only errors they add are an unparseable path or a missing token, and everything else repeats the proxy's error. HEAD not allowed (61), cleartext localhost upstream (12), unknown token (8), and upstream failures (4) all stay at ERROR.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
