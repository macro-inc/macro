---
pr: 8704
title: "fix(sdk): escape tag delimiters in mention tag JSON"
date: 2026-10-24
area: "sdk"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "lexical-core"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/lib/core/util/documentMentions.test.ts"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "packages/lexical-core/tests/mentions.test.ts"
  - "packages/sdk-docs/reference/src/mentions/functions/wrapXml.md"
  - "packages/sdk/src/mentions.ts"
  - "packages/sdk/tests/mentions.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): escape tag delimiters in mention tag JSON

[#8704](https://github.com/macro-inc/macro/pull/8704), merged 2026-10-24.

## Symptom

SDK-written document mentions could disappear when a title contained the mention's closing delimiter.

## Root cause

`wrapXml` placed raw `JSON.stringify` output between the tags, but mention readers stop at the first closing tag.

## Fix

The SDK escapes angle brackets and ampersands in the JSON payload so the tag scanners see only the outer delimiters. JSON parsing restores the original title, and the generated SDK bundle and reference are refreshed.

## How it was found

_not recorded_

## Prevention

`packages/sdk/tests/mentions.test.ts`, `packages/lexical-core/tests/mentions.test.ts`, and `apps/web/src/lib/core/util/documentMentions.test.ts` cover escaped output and decoding.

## Prior art

None found.
