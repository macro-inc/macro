---
pr: 665
title: "fix(ip-extractor): refuse a request with more than one X-Forwarded-For line"
date: 2026-12-10
area: "ip-extractor"
crates:
  - "ip_extractor"
  - "call_inbound"
paths:
  - "crates/comms/call/inbound/src/axum_router/test.rs"
  - "crates/platform/http/ip_extractor/AGENTS.md"
  - "crates/platform/http/ip_extractor/src/lib.rs"
  - "crates/platform/http/ip_extractor/src/test.rs"
  - "postmortems/2026/2026-12-10-pr665-refuse-a-request-with-more-than-one-forwarded-for-line.md"
severity: user-facing
source: written
---

# fix(ip-extractor): refuse a request with more than one X-Forwarded-For line

[#665](https://github.com/macro-inc/macro-internal/pull/665).

## Symptom

A caller could choose the address every per-IP limit built on `ClientIp`
counted it under (sign-in codes, passwordless sign-in, welcome email, guest
calls and chat, invite links, referrals) by sending its own extra
`X-Forwarded-For` line, and walk round those limits by rotating it.

## Root cause

`ClientIp::from_request_parts` read only the first `X-Forwarded-For` line
(`headers.get`) and took that line's last entry, assuming the load balancer's
appended address is there. Behind the load balancer in append mode, a request
that brings its own lines may have the balancer's address in another line
(how it treats several lines is not documented), so the first line can be
entirely the caller's.

## Fix

A request with more than one `X-Forwarded-For` line is refused with
`ClientIpError::MultipleForwardedFor` (400) before any line is parsed.
Taking the last line instead would still trust the caller if the balancer
extended the first one; refusing is right whichever line it extends, and
browsers and normal clients never send more than one. Every caller extracts
`ClientIp` directly (or through a rate-limit extractor whose rejection is
`ClientIp`'s), so all of them now refuse such a request; a caller that wants
to count it instead can extract `Result<ClientIp, ClientIpError>`.

## How it was found

Code reading while counting sign-in codes per caller in the MCP sign-in
broker.

## Prevention

`ip_extractor` tests refuse two lines in either order and before parsing
them (they fail on the old first-line read); `call_inbound` tests that a
second line is refused before the per-IP meeting budget is spent.

## Prior art

- [#14906](https://github.com/macro-inc/macro/pull/14906)
  `postmortems/2026/2026-12-08-pr14906-count-and-check-login-codes-under-one-address.md`:
  a limit keyed on caller-controlled spelling is walked round by varying it;
  count only a value the caller cannot choose.
