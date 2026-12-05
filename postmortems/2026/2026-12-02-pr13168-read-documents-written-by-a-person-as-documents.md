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
source: enriched
---

# fix(universal-input): read documents written by a person as documents

[#13168](https://github.com/macro-inc/macro/pull/13168), merged 2026-12-02.

## Symptom

A request for documents written by someone could search all item types for the author phrase. Failover spans also mislabeled timeouts as invalid extraction.

## Root cause

The shared scope prompt did not preserve the named category in this phrasing, and fallback telemetry used one failure reason for distinct error types.

## Fix

`typed_search_scope_prompt.txt` asks for the named category regardless of following author or topic wording. `extraction_failure` records the failure class used by fallback.

## How it was found

A fallback result selected no type for a document-author request.

## Prevention

`crates/universal_input/src/outbound/test.rs` covers document scope, and `outbound/clairic/test.rs` checks fallback reasons.

## Prior art

None found.
