---
pr: 7409
title: "fix(databases): preserve Gemini tool JSON schemas"
date: 2026-10-02
area: "databases"
crates:
  - "agent"
paths:
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/agent/src/model/router.rs"
severity: user-facing
source: enriched
---

# fix(databases): preserve Gemini tool JSON schemas

[#7409](https://github.com/macro-inc/macro/pull/7409), merged 2026-10-02.

## Symptom

Gemini database tool requests could return HTTP 500 after a provider rejection or abort
the harness with a stack overflow.

## Root cause

Rig's legacy Gemini schema conversion turned a nullable enum into an invalid empty type
and recursively inlined references in database filters.

## Fix

`crates/agent/src/model/gemini.rs` adds a shared completion adapter that serializes tool
inputs via `parametersJsonSchema`. Both ordinary and streaming completions keep the
native JSON Schema.

## How it was found

_not recorded_

## Prevention

`crates/agent/src/model/gemini/test.rs` inspects streaming and ordinary HTTP payloads
for nullable enum and recursive filter schemas.

## Prior art

- [#6981](https://github.com/macro-inc/macro/pull/6981): Routes Gemini through its native client to preserve provider-specific tool call fields.
