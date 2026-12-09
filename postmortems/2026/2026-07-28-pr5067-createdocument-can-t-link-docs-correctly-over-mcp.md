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
source: enriched
---

# fix(prompt): CreateDocument can't link docs correctly over MCP

[#5067](https://github.com/macro-inc/macro/pull/5067), merged 2026-07-28.

## Symptom

Documents created through MCP contained links that did not render as working in-app item links.

## Root cause

The plain-URL rule in `mcp_item_links.rs` was broad enough to cover content the model wrote into Markdown documents.

## Fix

Scope the URL rule to MCP chat replies. Add `document_content_links.rs` to the in-app and MCP prompts so CreateDocument and EditDocument use mention markup for links in Markdown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
