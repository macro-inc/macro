---
pr: 1284
title: "fix(routines): cut oversized messages before the channel trigger judge"
date: 2026-12-12
area: "routines"
crates:
  - "jev_classifier_outbound"
  - "agent_trigger_outbound"
paths:
  - "crates/ai/primitives/jev_classifier/outbound/src/system_one.rs"
  - "crates/ai/primitives/jev_classifier/outbound/src/system_one/test.rs"
  - "crates/ai/sessions/agent_trigger/outbound/src/jev_judge.rs"
  - "crates/ai/sessions/agent_trigger/outbound/src/jev_judge/test.rs"
  - "postmortems/2026/2026-12-12-pr1284-cut-oversized-messages-before-the-channel-trigger-judge.md"
severity: user-facing
source: written
---

# fix(routines): cut oversized messages before the channel trigger judge

[#1284](https://github.com/macro-inc/macro-internal/pull/1284).

## Symptom

An unmentioned message meant for an agent in a channel thread sometimes got
no answer: about 18 times a day production logged "implicit trigger judge
failed; treating as not addressed", each "the classifier rejected the
request" after a System One 400.

## Root cause

The judge sends the classifier the thread transcript and the new message
(with image descriptions). The transcript is capped at 40 messages but not
in length, and the new message not at all, so a long post makes a request
the classifier refuses (inferred: the 400 body was never recorded). The
adapter dropped the rejection body, so the cause was invisible.

## Fix

The judge cuts the message to 4,000 characters (its head) and the transcript
to 12,000 (its newest end), marked `[...]`. The System One adapter records
`jev.request.bytes` and `jev.provider_error.code` (a numeric or identifier
code from the 4xx body, never the message) on `jev.evaluate` and its warning.

## How it was found

Production logs of the agent harness: every judge failure was a rejection,
matched by a System One warning with status 400. Reading the judge input
showed the uncapped message.

## Prevention

Unit tests: a message ten times over the cap is cut to its head, a long
transcript keeps its end, a 400 with a body is a non-retried rejection, and
the code parser drops free-text messages. If rejections persist, the new
span fields say whether size or something else is the cause.

## Prior art

None found: no earlier postmortem covers the trigger judge or System One
rejections; #1279 (open) handles privacy-judge rejections in memory, a
different caller.
