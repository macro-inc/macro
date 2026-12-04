---
pr: 8338
title: "fix(email): send content-length on bodyless outlook graph writes"
date: 2026-10-20
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: backfilled
---

# fix(email): send content-length on bodyless outlook graph writes

[#8338](https://github.com/macro-inc/macro/pull/8338), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Sending from Outlook always failed after #7461. Microsoft Graph requires `Content-Length: 0` on [`POST /me/messages/{id}/send`](https://learn.microsoft.com/en-us/graph/api/message-send?view=graph-rest-1.0). reqwest omits the header when a request has no body, so Graph answered with 411 Length Required. The transport mapped the 411 to a permanent error, and the draft worker marked the message `send_rejected`. Teo reproduced this with the same HTTP client: without the header Graph returns 411, and with it the request passes.

Nothing logged the underlying failure. The transport dropped the status, Graph error code, and body before the error reached the draft worker, so a `send_rejected` couldn't be diagnosed.

## Fix

```text
conditional_request ── bodyless POST/PATCH ──> + Content-Length: 0
        │
send_request ── non-2xx and not GET ──> warn!(method, path, status,
        │                                     graph_error_code, graph_request_id,
        │                                     body only if it has no Graph error code)
        └──> EmailApiError (mapping unchanged) ──> send_rejected / retry
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
