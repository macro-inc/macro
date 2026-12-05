---
pr: 12312
title: "fix(suggestions): group topics by the result their suggestions end at"
date: 2026-11-27
area: "suggestions"
crates:
  - "sdk"
  - "suggestions"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-scheduled-action/generated/schemas/topic.ts"
  - "apps/web/src/lib/service-clients/service-scheduled-action/openapi.json"
  - "crates/suggestions/AGENTS.md"
  - "crates/suggestions/src/domain/prompt.md"
  - "crates/suggestions/src/domain/topic.rs"
  - "docs/agent-guide/home.md"
  - "packages/sdk/generated/scheduled-action/types.gen.ts"
  - "packages/sdk/specs/scheduled-action.json"
  - "packages/sdk/src/entities/suggestions/namespace.ts"
severity: user-facing
source: enriched
---

# fix(suggestions): group topics by the result their suggestions end at

[#12312](https://github.com/macro-inc/macro/pull/12312), merged 2026-11-27.

## Symptom

For you grouped unrelated suggestions under the same vendor and missed groups of work
that shared an outcome across vendors.

## Root cause

The generation brief and topic schema described a topic as a shared thing, and taught
vendor and customer labels as examples.

## Fix

`crates/suggestions/src/domain/prompt.md` defines a topic by the result several
suggestions lead to and asks generation to reevaluate existing rows by that criterion.
`src/domain/topic.rs` and the SDK topic descriptions use the same definition.

## How it was found

Repeated generation on a real feed grouped suggestions by vendor while missing shared
outcomes.

## Prevention

No new regression test added.

## Prior art

None found.
