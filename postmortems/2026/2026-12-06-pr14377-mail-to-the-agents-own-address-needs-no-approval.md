---
pr: 14377
title: "fix(teammate): mail to the agent's own address never needs an approval"
date: 2026-12-06
area: "teammate"
crates: []
paths:
  - "packages/teammate/behavior/capabilities/approvals/contact.ts"
  - "packages/teammate/behavior/capabilities/approvals/context.ts"
severity: user-facing
source: written
---

# fix(teammate): mail to the agent's own address never needs an approval

[#14377](https://github.com/macro-inc/macro/pull/14377).

## Symptom

An agent asked to send a test email to its own mailbox was refused as
contacting someone outside the team (`contact_outsider`) and had to ask its
owner for an approval first.

## Root cause

`emailOutsiders` counted a recipient as inside only if it was on the team
(by the address in a member's Macro id) or had mailed the agent. The
agent's own mailbox address is neither: it is not a team member's id, and
mail the agent sends itself is outbound.

## Fix

A `mine` port reads the agent's own addresses (its mailbox's and its
account's), and `emailOutsiders` drops them before anything else.

## How it was found

Dev QA of approvals: a send to the agent's own address asked the owner.

## Prevention

`contact.test.ts` pins that the agent's own addresses, in any case or
display-name form, are never outsiders, while a real outsider in the same
send still is.

## Prior art

- [#13648](https://github.com/macro-inc/macro/pull/13648): added the
  `contact_outsider` check; it counted teammates and people who wrote
  first, but not the agent itself.
