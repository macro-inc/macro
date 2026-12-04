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
source: backfilled
---

# fix(email): refuse an agent's program on the calendar invite forward

[#11124](https://github.com/macro-inc/macro/pull/11124), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

`POST /email/calendar-events/{event_id}/forward` sends an email to arbitrary recipients, but it skipped the program check the REST send route applies. An agent's program (agent-attributed token, or a request marked `x-macro-code-execution`) could therefore send an email the user never saw, against the rule in `docs/architecture/email.md`.

## Fix

- The forward handler calls `refuse_program_send(attribution, headers, None)` before any work, the same rule as `POST /email/messages`: every agent run is refused with 403 `confirmation_required` and the send route's refusal message. The route takes no confirmation, so a program forwards through a review or a confirmed send instead.
- A person in the app and an owner routine (Routine attribution) forward as before.
- Tests cover an agent token, a person's token with the code-execution header, a person in the app, and an owner routine.
- The regenerated web client and SDK gain the new error code. The web forward hook reports it as a generic failure.
- `docs/architecture/email.md` and `crates/email/AGENTS.md` now list this route among those that refuse programs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
