---
pr: 1546
title: "fix(tests): remove duplicate fields from Rust test fixtures"
date: 2026-12-14
area: "tests"
crates:
  - "agent_session_inbound"
  - "opensearch_client"
paths:
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test/subagents.rs"
  - "crates/clients/vendors/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/clients/vendors/opensearch_client/tests/content_search/tag_groups.rs"
severity: ci
source: written
---

# fix(tests): remove duplicate fields from Rust test fixtures

[#1546](https://github.com/macro-inc/macro-internal/pull/1546).

## Symptom

All three Rust test shards stopped at compilation. The content search target
also failed to compile. Rust reported E0062 in three test fixtures.

## Root cause

While [#1321](https://github.com/macro-inc/macro-internal/pull/1321) was open,
two other changes supplied the same missing fields. The edits landed at
different positions in each struct literal, so Git retained both copies.
PR CI did not compile those test targets on the combined tree.

## Fix

Remove the three additions from #1321. Each fixture again sets
`pending_approvals` or `status_categories` exactly once.

## How it was found

The [Rust train run](https://github.com/macro-inc/macro-internal/actions/runs/49408078295)
reported both locations for each duplicate field.

## Prevention

Compile the affected test targets against current main before merging a
fixture repair. The existing library tests and the explicit `content_search`
target catch all three duplicates at compile time. No runtime assertion
could run before this failure.

## Prior art

- [#1301](https://github.com/macro-inc/macro-internal/pull/1301) initialized pending approvals in the subagent fixture.
- [#1355](https://github.com/macro-inc/macro-internal/pull/1355) initialized status categories in both search fixtures.
- [#14171](https://github.com/macro-inc/macro/pull/14171) removed a test attribute duplicated by a clean merge.
- [#863](https://github.com/macro-inc/macro-internal/pull/863) documented test targets that only compile after merge.
