---
pr: 825
title: "fix(mcp_auth_proxy): log where an MCP sign-in stops and in which browser"
date: 2026-12-10
area: "mcp_auth_proxy"
crates:
  - "mcp_auth_proxy_service"
paths:
  - "services/mcp_auth_proxy_service/src/inbound.rs"
  - "services/mcp_auth_proxy_service/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy_service/src/inbound/browser.rs"
  - "services/mcp_auth_proxy_service/src/inbound/browser/test.rs"
  - "postmortems/2026/2026-12-10-pr825-log-where-an-mcp-sign-in-stops-and-in-which-browser.md"
severity: user-facing
source: written
---

# fix(mcp_auth_proxy): log where an MCP sign-in stops and in which browser

[#825](https://github.com/macro-inc/macro-internal/pull/825).

## Symptom

Connecting a third-party assistant to Macro's remote MCP stopped during Macro
sign-in: Google sign-in never returned, and an email code was sent but never
entered. The broker logged no error.

## Root cause

Not confirmed. Every broker step succeeded up to the hand-off to Google or the
email code; the evidence points at the client's own sign-in browser (embedded
or remote, where Google refuses sign-in). The broker could not show it: no step
recorded the browser, and the email sign-in page refused a browser without the
binding cookie without logging.

## Fix

Each broker page logs its step with the user agent, `Sec-Fetch-Dest`,
`Sec-Fetch-Site` and whether the binding cookie came back; the cookie-less
email page refusal and every email outcome are logged.

## How it was found

Prod logs of the failed attempts, compared with other clients' sign-ins on the
same consent-then-Google path, and a headless-browser repro on dev.

## Prevention

Unit tests for reading the browser headers; the next failed attempt shows the
browser and the step where it stopped.

## Prior art

- PR 8987: withheld the MCP client's origin from FusionAuth (Referer), an
  earlier sign-in hand-off failure that also left the user stranded upstream.
- PR 9139: allowed Google's sign-in origin in FusionAuth, the same hand-off.
