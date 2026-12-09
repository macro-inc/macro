---
pr: 11124
title: "fix(email): refuse an agent's program on the calendar invite forward"
date: 2026-11-17
area: "email"
crates:
  - "email"
  - "email_service"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/forwardCalendarEventErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/email/AGENTS.md"
  - "docs/architecture/email.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "services/email_service/src/api/calendar_event_forward.rs"
  - "services/email_service/src/api/calendar_event_forward/test.rs"
severity: user-facing
source: enriched
---

# fix(email): refuse an agent's program on the calendar invite forward

[#11124](https://github.com/macro-inc/macro/pull/11124), merged 2026-11-17.

## Symptom

Calendar invitation forwarding could send agent-generated email without the review enforced on ordinary sends.

## Root cause

The forwarding handler omitted the shared program-send policy check.

## Fix

`services/email_service/src/api/calendar_event_forward.rs` runs the shared refusal check before forwarding. It returns the confirmation-required error and documents it in the SDK contract.

## How it was found

_not recorded_

## Prevention

`services/email_service/src/api/calendar_event_forward/test.rs` covers refusing programmatic sends and permitting ordinary forwarding.

## Prior art

None found.
