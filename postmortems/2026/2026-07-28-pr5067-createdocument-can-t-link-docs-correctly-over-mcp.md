---
pr: 5067
title: "fix(prompt): CreateDocument can't link docs correctly over MCP"
date: 2026-07-28
area: "prompt"
crates:
  - "prompt"
paths:
  - "crates/prompt/src/document_content_links.rs"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mcp_item_links.rs"
  - "crates/prompt/src/mentions.rs"
  - "crates/prompt/src/tool_usage.rs"
severity: user-facing
source: backfilled
---

# fix(prompt): CreateDocument can't link docs correctly over MCP

[#5067](https://github.com/macro-inc/macro/pull/5067), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Scopes the MCP "link items as plain URLs, never mention tags" rule to the model's own chat replies and adds a document-content-linking prompt section (composed into both the in-app and MCP instructions) so content written into a document via CreateDocument/EditDocument still uses `<m-document-mention>` tags, fixing task 2545.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
