---
pr: 14379
title: "fix(teammate): one owner DM per mail turn, with no internal message ids"
date: 2026-12-06
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-mailboxes.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/approvals/index.ts"
  - "packages/teammate/behavior/capabilities/approvals/test/approvals.test.ts"
  - "packages/teammate/behavior/capabilities/chat/receipts.ts"
  - "packages/teammate/behavior/capabilities/mailbox/failed.md"
  - "packages/teammate/behavior/capabilities/mailbox/prompt.ts"
  - "packages/teammate/behavior/capabilities/mailbox/screened.md"
  - "packages/teammate/behavior/capabilities/mailbox/test/arrivals.test.ts"
  - "packages/teammate/behavior/capabilities/mailbox/unanswered.md"
  - "packages/teammate/behavior/events/handlers/mailbox.ts"
  - "postmortems/2026/2026-12-06-pr14379-one-owner-dm-per-mail-turn-with-no-internal-message-ids.md"
severity: user-facing
source: written
---

# fix(teammate): one owner DM per mail turn, with no internal message ids

[#14379](https://github.com/macro-inc/macro/pull/14379), opened 2026-12-06.

## Symptom

One inbound email left the owner two DM lines about it: the agent's own, and the code's fallback "An email to my mailbox (message `<uuid>`) came in and I didn't reply.", which also showed an internal message id.

## Root cause

The mail turn (`events/handlers/mailbox.ts`) decides whether its run told the owner from the receipts its wake filed. `dmOwner` files one; `confirmWithPeople`, added later, posts an approval card in the owner's DM and filed none, so a run that asked its owner on a card looked silent and got the fallback. The notices' templates named `{{messageId}}`, and the agent's quoted last sentence often repeated the id its wake prompt gave it.

## Fix

`confirmWithPeople` files an `approval` receipt in the card's conversation, which `deliveryIn` counts as posted. The unanswered, failed and screened-out notices drop the id, and the unanswered one takes the id out of the agent's quoted words.

## How it was found

QA: one email arrival produced two owner DM lines.

## Prevention

`approvals.test.ts` checks an ask files its receipt; `arrivals.test.ts` checks a turn that asked on a card gets no second DM and that no owner notice contains the message id. A new capability that posts for a wake files a receipt, or every handler that reads receipts takes it for silence.

## Prior art

- #13279: introduced the unanswered-mail fallback and its receipt check; it counted only email and owner-DM posts.
- #13849: made every mail turn end with an owner notice; those notices carried the message id.
- #13648: added `confirmWithPeople` cards in the owner's DM without a receipt.
