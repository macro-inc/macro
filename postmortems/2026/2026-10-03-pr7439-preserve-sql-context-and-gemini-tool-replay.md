---
pr: 7439
title: "fix(databases): preserve SQL context and Gemini tool replay"
date: 2026-10-03
area: "databases"
crates:
  - "agent"
  - "document_cognition_service"
  - "prompt"
  - "web"
paths:
  - "apps/web/src/features/database-query/queries/query-source.test.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/database-query-prompt.ts"
  - "apps/web/src/lib/service-clients/service-cognition/database-query.test.ts"
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/prompt/src/databases.md"
  - "crates/prompt/src/databases.rs"
  - "crates/prompt/src/databases/test.rs"
  - "crates/prompt/src/lib.rs"
  - "docs/AGENT_GUIDE/databases.md"
  - "services/document_cognition_service/src/api/structured_completion.rs"
  - "services/document_cognition_service/src/api/tool_selection.rs"
  - "services/document_cognition_service/src/api/tool_selection/test.rs"
severity: user-facing
source: enriched
---

# fix(databases): preserve SQL context and Gemini tool replay

[#7439](https://github.com/macro-inc/macro/pull/7439), merged 2026-10-03.

## Symptom

Database questions could query successfully but fail when Gemini tried to format the answer.

## Root cause

The Gemini adapter replayed a persisted tool result's internal ID as its function name. The answer phase also relied on frontend SQL guidance that could lag the registered tools.

## Fix

`gemini.rs` restores result names from matching tool calls while preserving IDs and signatures in streamed and non-streamed requests. The database completion phases receive schema guidance from the registered tools, and `database-query-prompt.ts` drops the frontend dialect copy.

## How it was found

A trace placed the 400 in answer formatting. A synthetic Gemini request reproduced it and succeeded when only the function response name was corrected.

## Prevention

`crates/agent/src/model/gemini/test.rs` checks serialized replay for parallel successful and failed tools in both request paths. `crates/prompt/src/databases/test.rs` and `services/document_cognition_service/src/api/tool_selection/test.rs` cover database guidance and capability selection.

## Prior art

- [#6981](https://github.com/macro-inc/macro/pull/6981): Earlier fix for preserving Gemini tool replay signatures.
- [#7409](https://github.com/macro-inc/macro/pull/7409): Earlier fix for Gemini tool schema serialization.
