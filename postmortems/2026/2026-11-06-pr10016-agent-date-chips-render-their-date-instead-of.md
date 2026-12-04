---
pr: 10016
title: "fix(markdown): agent date chips render their date instead of \"Unknown Date\""
date: 2026-11-06
area: "markdown"
crates:
  - "lexical-core"
  - "mention_utils"
  - "prompt"
paths:
  - "Cargo.lock"
  - "crates/mention_utils/Cargo.toml"
  - "crates/mention_utils/src/parse.rs"
  - "crates/mention_utils/src/tests.rs"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mentions.rs"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/nodes/DateMentionNode.ts"
  - "packages/lexical-core/tests/date-mention-import.test.ts"
  - "packages/lexical-core/transformers/mentions.ts"
  - "packages/lexical-core/utils/parsers.ts"
severity: user-facing
source: enriched
---

# fix(markdown): agent date chips render their date instead of "Unknown Date"

[#10016](https://github.com/macro-inc/macro/pull/10016), merged 2026-11-06.

## Symptom

An agent reply could render an Unknown Date chip for a valid ISO date.

## Root cause

The date mention importer always parsed the tag body as JSON, but the agent emitted a bare date string.

## Fix

`parseDateMentionBody` accepts valid bare ISO dates and timestamps in addition to JSON. The Rust mention parser also accepts those forms, and the prompt clarifies the JSON format.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/date-mention-import.test.ts` and `crates/mention_utils/src/tests.rs` cover bare date parsing.

## Prior art

None found.
