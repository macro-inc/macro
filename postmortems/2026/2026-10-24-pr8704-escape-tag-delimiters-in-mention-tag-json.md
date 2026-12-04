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
source: backfilled
---

# fix(sdk): escape tag delimiters in mention tag JSON

[#8704](https://github.com/macro-inc/macro/pull/8704), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`wrapXml` wrote `JSON.stringify` output straight between the mention tags, and every reader (the web `getDocumentMentions`, lexical-core's parsers and markdown import) takes everything up to the first closing tag. So a document named `</m-document-mention>` ended its mention early, the JSON failed to parse, and the mention was dropped. The SDK now writes `<`, `>` and `&` in the payload as `<`, `>` and `&`, which `JSON.parse` decodes back to the original text, matching what Rust's `mention_utils::serialize::tag_json` already does for `<` and `>`. Tests cover the SDK output and both parsers reading an escaped name; the code-mode bundle, its documentation JSON and the SDK reference are regenerated. The SDK version is not bumped, matching recent SDK changes. Left out: Rust's `mention_utils::serialize::document_mention` still serializes without `tag_json`, so markdown document mentions written by the backend keep the same gap.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/documentMentions.test.ts`
- `packages/lexical-core/tests/mentions.test.ts`
- `packages/sdk/tests/mentions.test.ts`

## Prior art

_not recorded_
