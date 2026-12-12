---
pr: 1249
title: "fix(observability): log expected ping and token-revocation refusals at info, not error"
date: 2026-12-12
area: "observability"
crates:
  - "notification_service"
  - "mcp_auth_proxy"
paths:
  - "services/notification_service/src/ping.rs"
  - "services/notification_service/src/ping/test.rs"
  - "services/mcp_auth_proxy_service/src/domain/service.rs"
  - "services/mcp_auth_proxy_service/src/domain/service/test.rs"
  - "postmortems/2026/2026-12-12-pr1249-log-expected-ping-and-token-revocation-refusals-at-info-not-error.md"
severity: internal
source: written
---

# fix(observability): log expected ping and token-revocation refusals at info, not error

[#1249](https://github.com/macro-inc/macro-internal/pull/1249).

## Symptom

Production ERROR logs for normal answers: about 85 a week of "agent
notifications are not enabled for this account" from `notification.send_ping`,
and about 9 of "access tokens cannot be revoked" from the MCP auth proxy's
`revoke_token`.

## Root cause

Both functions carried `err` on `#[tracing::instrument]`, which logs every
`Err` at ERROR. A sender whose `enable-agent-notifications` flag is off gets a
403, and a client revoking an access token gets RFC 7009's
`unsupported_token_type` 400: both are refusals the caller is meant to get, not
faults.

## Fix

`notification.send_ping` drops `err` and logs its result through
`PingError::log`: caller refusals (flag off, bad draft, unusable link,
exhausted allowance) at INFO, an unreadable flag or internal failure at ERROR.
`revoke_token` drops `err` and logs its client refusals at INFO; a client
revoking another's grant still warns, and the router still logs binding-store
and upstream faults at ERROR.

## How it was found

Production log volume by message and span.

## Prevention

Level assertions with an in-test `tracing` subscriber (no
`tracing-subscriber`): the flag-off ping logs only INFO while an unreadable
flag still logs ERROR (`ping/test.rs`), and revoking an access token logs
nothing above INFO (`domain/service/test.rs`). Both failed before the change.

## Prior art

PR 1236 (`2026-12-12-pr1236-log-tool-argument-mismatches-at-warn-naming-the-tool.md`)
and PR 1244 moved other expected failures off ERROR; PR 1182
(`2026-12-12-pr1182-stop-marking-refused-images-as-span-errors.md`) stopped
marking refusals as span errors. Same lesson: `err` on `instrument` is for
faults, so a function that returns expected refusals logs them itself.
