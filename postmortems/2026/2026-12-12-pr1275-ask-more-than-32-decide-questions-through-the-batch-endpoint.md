---
pr: 1275
title: "fix(sdk): ask more than 32 decide questions through the batch endpoint"
date: 2026-12-12
area: "sdk"
crates:
  - "packages/sdk"
  - "jev_classifier_core"
paths:
  - "crates/ai/primitives/jev_classifier/core/src/models.rs"
  - "packages/sdk/src/entities/ai/namespace.ts"
  - "packages/sdk/tests/ai.test.ts"
  - "postmortems/2026/2026-12-12-pr1275-ask-more-than-32-decide-questions-through-the-batch-endpoint.md"
severity: user-facing
source: written
---

# fix(sdk): ask more than 32 decide questions through the batch endpoint

[#1275](https://github.com/macro-inc/macro-internal/pull/1275).

## Symptom

Programs (routine code steps) calling `macro.ai.decide` with more than 32
questions failed with a 400, about 359 times a day, each logged at ERROR.

## Root cause

`/cognition/decisions` takes 1 to 32 questions; `/decisions/batch` takes up
to 256. The SDK's `decide` always called the first, and neither its docs (all
code mode shows a model) nor the 400 mentioned the cap or `decideInBatches`.

## Fix

`decide` sends more than 32 questions to `/decisions/batch` and throws a
`MacroError` naming any unanswered keys, so its result stays complete. Its
docs lead with the 1-256 range, and the server's over-limit message names the
batch endpoint and `macro.ai.decideInBatches`.

## How it was found

Production error logs on the agent harness's decisions handler, all "ask
between 1 and 32 yes/no questions"; a sampled trace led from
`routine.event_run` to the 400.

## Prevention

SDK unit tests: 40 questions go only to the batch endpoint, and unanswered
batch keys throw. Client 400s on this route still log at ERROR; demoting them
is a separate change.

## Prior art

None found: no earlier fix touches `decide` or the decision limits.
