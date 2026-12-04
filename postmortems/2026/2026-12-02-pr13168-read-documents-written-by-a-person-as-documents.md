---
pr: 13168
title: "fix(universal-input): read documents written by a person as documents"
date: 2026-12-02
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "Cargo.lock"
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/Cargo.toml"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/typed_search_scope_prompt.txt"
  - "crates/universal_input/src/domain.rs"
  - "crates/universal_input/src/domain/fallback.rs"
  - "crates/universal_input/src/inbound/axum_router.rs"
  - "crates/universal_input/src/lib.rs"
  - "crates/universal_input/src/outbound/clairic.rs"
  - "crates/universal_input/src/outbound/clairic/test.rs"
  - "crates/universal_input/src/outbound/test.rs"
  - "crates/universal_input/src/telemetry.rs"
  - "crates/universal_input/src/test_spans.rs"
  - "deny.toml"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(universal-input): read documents written by a person as documents

[#13168](https://github.com/macro-inc/macro/pull/13168), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

When Clairic fails, the fallback extraction model picks the search type. It answered "find documents written by Person A" with no scope, so the draft became a search of every kind of item for the words "written by Person A", which finds next to nothing. Separately, the failover span recorded every Clairic failure as `invalid_extraction`, though most were timeouts, so traces could not say why the fallback answered.

## Fix

**Search type.** The scope prompt (`typed_search_scope_prompt.txt`) is where both models decide the type, so the fix is there. It now asks for the category word alone, as the draft writes it ("standup notes from Sam" is notes). The category stays the scope whatever follows it: an author, a topic or a time. The answer is null when the draft names no category, or uses one only inside its topic. The fallback model against the expected type (before: 5 or 10 runs per draft; after: 5):

| Drafts | Before | After |
| --- | --- | --- |
| "find documents/docs/files written by …" (5 drafts) | all in 42 of 45 runs | right in 25 of 25 runs |
| 20 other drafts (channels, tasks, email, calls, folders, notes, topic-only searches), by each draft's majority answer | 14 right | 19 right |

Clairic, 3 runs per draft over the same 26 drafts: right on every draft it answered, except "find the calls migration runbook", which went from all to calls. "search for the email migration plan" went from email to all, and "look up the pricing deck" and "show me the task tracker spreadsheet" no longer fail.

The new live test `search_type_reads_documents_written_by_a_person` checks the production composition, Clairic alone and the fallback alone. It failed 10 of 10 runs before this change, on the fallback (and once on the composition), and passes 10 of 10 after. `search_query_excludes_consumed_filters_without_losing_the_topic` also selects types through the composition: it passed 3 of 10 runs before, failing mostly on the type (the frogs doc read as all, channel drafts given another type), and 9 of 10 after. The remaining failure was a channel name that kept its leading hash sign, a field extraction miss rather than the type.

**Fallback reason.** `extraction_failure` used to turn every Clairic failure into `InputError::Extraction`. It now returns its own kind for each:
- a timeout: new `InputError::Timeout` (`timeout`);
- HTTP 429: new `InputError::RateLimited` (`rate_limited`);
- transport and other HTTP failures: the existing `InputError::Unavailable` (`unavailable`);
- an answer that cannot be used: still `Extraction` (`invalid_extraction`).

The failover falls back on all four and records the kind as `input.fallback_reason`. The provider span's `input.failure` keeps the finer category, now including `rate_limited`. The new variants carry the same message and HTTP 503 as `Extraction`, so nothing changes for people. Clairic only runs behind the failover, which drops its error once the fallback answers.

## How it was found

_not recorded_

## Prevention

- `test_spans` (`src/test_spans.rs`, test-only) keeps the fields of closed spans through one global subscriber per test binary, following the agent egress telemetry tests. `tracing-subscriber` becomes a dev-dependency.
- `the_failover_records_why_clairic_was_passed_over` runs a stalled, rate-limited, failing and unusable Clairic behind the real failover and checks the recorded reason. The Clairic status and timeout tests now expect their own kinds. All three fail on the previous sources.

## Prior art

_not recorded_
