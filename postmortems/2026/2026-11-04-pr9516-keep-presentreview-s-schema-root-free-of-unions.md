---
pr: 9516
title: "fix(agent-reviews): keep PresentReview's schema root free of unions"
date: 2026-11-04
area: "agent-reviews"
crates:
  - "agent_code_mode"
paths:
  - "crates/agent_code_mode/src/inbound/reviews.rs"
  - "crates/agent_code_mode/src/inbound/reviews/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-reviews): keep PresentReview's schema root free of unions

[#9516](https://github.com/macro-inc/macro/pull/9516), merged 2026-11-04.

## Symptom

Claude agent turns failed because the provider rejected a tool's input schema.

## Root cause

Flattening `ReviewDrafts` into `CreateReview` put a root union in the `PresentReview` schema, which the provider does not accept.

## Fix

In `agent_code_mode/src/inbound/reviews.rs`, the advertised schema uses an object with the draft union nested under its items. Runtime decoding still uses `CreateReview` for kind validation.

## How it was found

_not recorded_

## Prevention

`reviews/test.rs` checks the schema root and validates matching and mismatched draft kinds.

## Prior art

- [#9433](https://github.com/macro-inc/macro/pull/9433): Flattened the tagged draft data into the review input.
