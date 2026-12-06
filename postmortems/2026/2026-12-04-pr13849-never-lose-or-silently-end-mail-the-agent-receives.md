---
pr: 13849
title: "fix(teammate): never lose or silently end mail the agent receives"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/mailbox/arrivals.ts"
  - "packages/teammate/behavior/capabilities/mailbox/failed.md"
  - "packages/teammate/behavior/capabilities/mailbox/index.ts"
  - "packages/teammate/behavior/capabilities/mailbox/prompt.ts"
  - "packages/teammate/behavior/capabilities/mailbox/refused-reply.md"
  - "packages/teammate/behavior/capabilities/mailbox/test/arrivals.test.ts"
  - "packages/teammate/behavior/capabilities/mailbox/test/capabilities.test.ts"
  - "packages/teammate/behavior/events/handlers/mailbox.ts"
  - "postmortems/2026/2026-12-04-pr13849-never-lose-or-silently-end-mail-the-agent-receives.md"
severity: user-facing
source: written
---

# fix(teammate): never lose or silently end mail the agent receives

[#13849](https://github.com/macro-inc/macro/pull/13849), merged 2026-12-04.

## Symptom

Mail sent to an agent teammate could go unanswered with the owner never told: mail that arrived between two reconnects after an empty first catch-up never woke the agent, a failed wake or an unsent high-risk notice ended in silence, and nothing but the prompt stopped a reply to medium-risk mail.

## Root cause

`catchUp` wrote no ledger when Macro had kept nothing, so the next reconnect was still a "first start" and marked everything handled. `mailTurn` called `mailLedger.done` in a `finally`, however the turn ended. `replyToMyEmail` never looked at the message's injection risk.

## Fix

A catch-up on a never-written ledger always writes it, and only a never-written ledger is a first start. A failed wake tells the owner; a notice that can't be sent gives the message back unhandled (`MailLedger.release`) for the next catch-up. `replyToMyEmail` refuses `medium` and `high` risk mail.

## How it was found

Code reading (an audit of the teammate runtime).

## Prevention

Tests in `mailbox/test/arrivals.test.ts` (empty first catch-up then reopen; failed wake; unreachable owner) and `mailbox/test/capabilities.test.ts` (medium and high risk refused); `mailbox.turn.notice` on the span.

## Prior art

- #11540: catch-up needs a durable cursor, or what arrives during a restart is missed.
- #13279: introduced the arrivals flow and the rule that mail never ends in silence; its reply rule was prompt-only, which this closes in code.
- #13250: added `injectionRisk` to the mail read, which the new check uses.
