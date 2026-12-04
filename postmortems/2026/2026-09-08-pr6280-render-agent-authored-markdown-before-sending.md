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
source: backfilled
---

# fix(email): render agent-authored markdown before sending

[#6280](https://github.com/macro-inc/macro/pull/6280), merged 2026-09-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `bun test src/lib/html.test.ts` — 5 pass (structure, links, tables, text alternative, globals restored)
- `cargo test -p email --lib --features inbound,ai_tools,ai_schema toolset::test` — 15 pass, incl. 4 new format-resolution cases
- `cargo check --workspace` — clean
- `cargo clippy -p email -p ai_tools -p lexical_client -p search_processing_service --all-features` — clean
- `bun run check` in lexical-service — clean

Tables render correctly with the real node set (they did not with stock transformers, which is why the node set matters here).

## Prior art

_not recorded_
