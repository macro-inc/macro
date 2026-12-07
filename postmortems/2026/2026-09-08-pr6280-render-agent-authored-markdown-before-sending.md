---
pr: 6280
title: "fix(email): render agent-authored markdown before sending"
date: 2026-09-08
area: "email"
crates:
  - "ai_tools"
  - "docs"
  - "document_cognition_service"
  - "email"
  - "lexical-service"
  - "lexical_client"
  - "mcp_service"
  - "memory"
  - "models_search"
  - "search_processing_service"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/docs/AI/mcp/tools/send-email.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "bun.lock"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/email/Cargo.toml"
  - "crates/email/src/inbound/toolset.rs"
  - "crates/email/src/inbound/toolset/send_email.rs"
  - "crates/email/src/inbound/toolset/test.rs"
  - "crates/lexical_client/Cargo.toml"
  - "crates/lexical_client/src/parse_markdown.rs"
  - "crates/lexical_client/src/types.rs"
  - "crates/memory/src/context.rs"
  - "crates/models_search/src/document.rs"
  - "nix-support/node_modules-hashes.json"
  - "services/document_cognition_service/src/api/context/test.rs"
  - "services/document_cognition_service/src/main.rs"
  - "services/lexical-service/package.json"
  - "services/lexical-service/src/endpoints/html.ts"
  - "services/lexical-service/src/index.ts"
  - "services/lexical-service/src/lib/html.test.ts"
  - "services/lexical-service/src/lib/html.ts"
  - "services/mcp_service/src/context.rs"
  - "services/search_processing_service/src/parsers/markdown.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
severity: user-facing
source: enriched
---

# fix(email): render agent-authored markdown before sending

[#6280](https://github.com/macro-inc/macro/pull/6280), merged 2026-09-08.

## Symptom

Agent-authored email failed with a base64 HTML decode error when no composer processed the body.

## Root cause

The tool passed Markdown to `CreateDraftInput.body_html`, which the draft service expects as base64url HTML.

## Fix

Render Markdown through the Lexical service HTML endpoint and encode the result in `SendEmail`, also filling the plain-text body. Keep the composer path for already encoded HTML.

## How it was found

Development logs showed four decode failures in the agent send path.

## Prevention

Cover body handling in `crates/email/src/inbound/toolset/test.rs` and HTML rendering in `services/lexical-service/src/lib/html.test.ts`.

## Prior art

None found.
