---
pr: 14378
title: "fix(teammate): one approval card per action, and a reason the agent can tell"
date: 2026-12-06
area: "teammate"
crates: []
paths:
  - "packages/teammate/behavior/capabilities/approvals/index.ts"
  - "packages/teammate/behavior/capabilities/approvals/pending.ts"
  - "packages/teammate/behavior/capabilities/browser/danger.ts"
  - "packages/teammate/behavior/prompt/charter/macro.md"
severity: user-facing
source: written
---

# fix(teammate): one approval card per action, and a reason the agent can tell

[#14378](https://github.com/macro-inc/macro/pull/14378).

## Symptom

- One email the agent wanted to send produced two approval cards in its
  owner's DM: a follow-up turn asked, and the retry asked again.
- Asked why the send failed, the agent answered that it couldn't share the
  raw diagnostic or the internal function name, so the owner got no reason.

## Root cause

- `confirmWithPeople` made a new request on every call. Nothing tied a
  request to the action it was for, so a second turn about the same email
  could not find the one already open.
- The refusal (`DangerousAction`) was written for the agent: function
  names and calls. The charter forbids showing those to people, so the
  agent had nothing it was allowed to repeat.

## Fix

- A refusal names its action (`email: <purpose>`, `dm: <person>`,
  `post: <channel>`), and `confirmWithPeople` takes it. Asking again about
  an action whose request is still open returns that request
  (`approvals.asked_again` on the span). Without an action, the same
  question counts as the same action. The key is hashed in the run bucket.
- Every refusal carries `reason`: one plain sentence for people, quoted in
  the refusal. The charter says to tell people why something failed in
  plain words and never to answer that it can't.

## How it was found

Dev QA of approvals on a test teammate's mailbox.

## Prevention

`approvals.test.ts` pins one card per open action and a new one after an
answer. `contact.test.ts` pins the refusal's action and reason.

## Prior art

- [#13648](https://github.com/macro-inc/macro/pull/13648): introduced
  approvals and the refusal text this fixes.
- [#14377](https://github.com/macro-inc/macro/pull/14377): the other fix
  from the same QA pass (mail to the agent's own address).
