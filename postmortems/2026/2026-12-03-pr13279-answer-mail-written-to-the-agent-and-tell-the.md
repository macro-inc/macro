---
pr: 13279
title: "fix(teammate): answer mail written to the agent, and tell the owner of any left unanswered"
date: 2026-12-03
area: "teammate"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "docs/design/agent-mailboxes.md"
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/chat/receipts.ts"
  - "packages/teammate/behavior/capabilities/mailbox/arrived.md"
  - "packages/teammate/behavior/capabilities/mailbox/guidance.md"
  - "packages/teammate/behavior/capabilities/mailbox/index.ts"
  - "packages/teammate/behavior/capabilities/mailbox/prompt.ts"
  - "packages/teammate/behavior/capabilities/mailbox/test/arrivals.test.ts"
  - "packages/teammate/behavior/capabilities/mailbox/test/capabilities.test.ts"
  - "packages/teammate/behavior/capabilities/mailbox/unanswered.md"
  - "packages/teammate/behavior/events/handlers/mailbox.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: enriched
---

# fix(teammate): answer mail written to the agent, and tell the owner of any left unanswered

[#13279](https://github.com/macro-inc/macro/pull/13279), merged 2026-12-03.

## Symptom

Email addressed to an agent teammate could wake it without producing a reply or notifying its owner.

## Root cause

The arrival prompt asked the agent to reply only when it served its owner's purposes, and the mail flow lacked a follow-up when the turn sent nothing.

## Fix

The mailbox prompt asks the agent to answer mail addressed to it subject to the owner's boundaries. Send and reply record receipts, and a turn with no email or owner chat sends the owner's DM a short outcome notice.

## How it was found

_not recorded_

## Prevention

`teammate/behavior/capabilities/mailbox/test/arrivals.test.ts` and `capabilities.test.ts` update mailbox behavior coverage.

## Prior art

None found.
