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
source: enriched
---

# fix(whatsapp-session): ship application logs to Datadog over TLS on 443

[#8971](https://github.com/macro-inc/macro/pull/8971), merged 2026-10-28.

## Symptom

Application logs from the WhatsApp session service did not reach Datadog.

## Root cause

The FireLens output used HTTP port 80 while the security group's egress only allowed 443.

## Fix

Set TLS on and port 443 in `infra/stacks/whatsapp-session-service/service.ts`. Log delivery now uses the allowed outbound port.

## How it was found

Development log forwarding showed flush timeouts and unretryable chunks.

## Prevention

No new regression test added.

## Prior art

None found.
