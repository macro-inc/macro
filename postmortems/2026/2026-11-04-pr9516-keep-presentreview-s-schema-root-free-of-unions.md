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
source: backfilled
---

# fix(agent-reviews): keep PresentReview's schema root free of unions

[#9516](https://github.com/macro-inc/macro/pull/9516), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

#9433 flattened the kind-tagged `ReviewDrafts` into `CreateReview`, which put an `anyOf` at the root of the `PresentReview` input schema. Anthropic rejects any request whose tools carry a root `oneOf`/`allOf`/`anyOf`:

```
tools.26.custom.input_schema: input_schema does not support oneOf, allOf, or anyOf at the top level
```

`PresentReview` is in every harness's toolset, so Claude agent turns fail outright.

## Fix

- `PresentReview` advertises a schema-only mirror: `kind`, `title`, `executionId`, and `drafts` whose items are the email / calendar / import draft shapes. The union now sits under `drafts.items`, where providers accept it.
- Deserialization still goes through `CreateReview`, so kind ↔ drafts pairing and validation are unchanged.
- Tests assert the root has no union and that kind-tagged drafts still decode (and mismatches still fail).

`validate_tool_schema` should also reject root unions so this can't recur; that's being added separately.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
