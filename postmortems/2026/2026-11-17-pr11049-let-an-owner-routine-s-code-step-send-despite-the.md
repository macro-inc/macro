---
pr: 11049
title: "fix(authorization): let an owner routine's code step send despite the code-execution header"
date: 2026-11-17
area: "authorization"
crates:
  - "calendar_events"
  - "code_execution"
  - "email"
  - "macro_authorization"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/code_execution/AGENTS.md"
  - "crates/email/src/inbound/axum/send_router/test.rs"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/domain/models.rs"
  - "crates/macro_authorization/src/inbound/axum/program.rs"
  - "crates/macro_authorization/src/inbound/axum/program/test.rs"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(authorization): let an owner routine's code step send despite the code-execution header

[#11049](https://github.com/macro-inc/macro/pull/11049), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Owner routines are meant to send email and create events on a schedule (`a_routine_owner_token_may_send`). But the code runtime (`code_execution`'s bootstrap) marks every request a code step makes with `x-macro-code-execution`, owner routines included, and `is_agent_run` treated that header as an agent run on its own. So an owner routine's code step (`dangerously_operate_as_user`) had its unquoted sends, schedules and event creates refused. The header is produced inside the program's process and should never decide alone.

## Fix

- **`is_agent_run` decides from the signed claims.**
  - A token signed for an agent is always an agent run, with or without the header. That includes a routine acting as its agent (the default, which signs `agent_id`).
  - A token signed for a routine with no agent (an owner step) never is.
  - The header counts only for a credential that signs no program.
  - The routes that use it, so owner routine code steps now pass:
    - email send and schedule (`refuse_program_send`);
    - calendar create (`refuse_program_create`).
- **Calendar copies: a deliberate behaviour change.** An owner routine step cannot open a copy of a meeting, so letting the server pick one could change another inbox's. The update, delete and invite-guests routes now require the copy's `inbox` from every program run (`is_program_run`), owner steps included, not only agent runs. A signed owner routine token now has to name the copy even without the header, which it did not before.
- **Unchanged:**
  - Review decisions, held tool-call approvals and elicitation answers still refuse every program run (`is_program_run`).
  - Call tokens stay refused to every program, owner routine steps included, on purpose: a call token is a live LiveKit credential. Since #10987 the call routes refuse it by the signed claims (`is_program_run`), not by the header, so this PR does not touch them.
  - Channel-mention runs (#10477) sign an agent, so they stay refused here, and their own claim refusals are separate.
- The rule is documented in the `macro_authorization`, `code_execution` and `calendar_events` AGENTS.md and in `docs/architecture/email.md`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
