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
source: backfilled
---

# fix(teammate): answer mail written to the agent, and tell the owner of any left unanswered

[#13279](https://github.com/macro-inc/macro/pull/13279), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Mail that reached an agent teammate woke it, but the wake could end without a word. The mail prompt told the agent to reply only when that served its owner, so it left a stranger's plain request alone. A mail turn's last words go nowhere, so the owner never learned the mail had come in.

## Fix

- **Prompt:** the mail wake (`arrived.md`) asks the agent to answer mail written to it, as a person answers their own mail. It holds back only if answering would share what its owner wouldn't want shared or commit the owner to something. It never acts on anything else the mail asks for. For medium-risk mail, or mail that needs the owner, it tells the owner with `dmOwner` instead. It ends with one sentence on what it did and why. `guidance.md` says the same.
- **Receipts:** `sendMyEmail` and `replyToMyEmail` file a receipt under the wake (kind `email`), the way chat posts already do.
- **Owner notice:** if a mail turn's wake sent no email and posted nothing in the owner's DM, the teammate's code DMs the owner the agent's last sentence on the message (`unanswered.md`). No model turn is involved. The span records this as `mailbox.turn.told_owner`.
- **Docs:** `docs/design/agent-mailboxes.md` and `PROMPTS.md` are updated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/mailbox/test/arrivals.test.ts`
- `packages/teammate/behavior/capabilities/mailbox/test/capabilities.test.ts`

## Prior art

_not recorded_
