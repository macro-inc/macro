---
pr: 8971
title: "fix(whatsapp-session): ship application logs to Datadog over TLS on 443"
date: 2026-10-28
area: "whatsapp-session"
crates: []
paths:
  - "infra/stacks/whatsapp-session-service/AGENTS.md"
  - "infra/stacks/whatsapp-session-service/service.ts"
severity: internal
source: backfilled
---

# fix(whatsapp-session): ship application logs to Datadog over TLS on 443

[#8971](https://github.com/macro-inc/macro/pull/8971), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The WhatsApp session service's security group only allows egress on 443,
but its FireLens Datadog output used Fluent Bit's default of plain HTTP on
port 80. In dev, every flush to `http-intake.logs.us5.datadoghq.com:80`
times out and the chunk is dropped (`cannot be retried`), so none of the
service's application logs reach Datadog. Other services allow all
egress, which is why the same options work for them.

## Fix

- `infra/stacks/whatsapp-session-service/service.ts`: set `TLS on` and
  `Port 443` on the Datadog log output.
- The stack's `AGENTS.md` records why.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
