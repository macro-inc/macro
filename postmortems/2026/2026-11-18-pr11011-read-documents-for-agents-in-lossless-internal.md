---
pr: 11011
title: "fix(agents): read documents for agents in lossless internal markdown"
date: 2026-11-18
area: "agents"
crates:
  - "agent_trigger"
  - "ai-editing-worker"
  - "collab_surface"
  - "documents"
  - "initiative"
  - "lexical-core"
  - "lexical_client"
  - "sdk"
  - "skills"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/initiativeDescription.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_trigger/src/outbound/dss_task_assignment_context.rs"
  - "crates/agent_trigger/src/outbound/dss_task_assignment_context/test.rs"
  - "crates/collab_surface/Cargo.toml"
  - "crates/collab_surface/src/domain/ports.rs"
  - "crates/collab_surface/src/outbound/surface_init.rs"
  - "crates/collab_surface/src/outbound/surface_init/test.rs"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/domain/text.rs"
  - "crates/documents/src/outbound/markdown_text.rs"
  - "crates/documents/src/outbound/markdown_text/test.rs"
  - "crates/initiative/src/domain/ports.rs"
  - "crates/initiative/src/inbound/axum_router/description.rs"
  - "crates/lexical_client/AGENTS.md"
  - "crates/lexical_client/src/parse_markdown.rs"
  - "crates/skills/src/outbound/document_skill_reader.rs"
  - "docs/agent-guide/ai-chat.md"
  - "packages/lexical-core/nodes/AgentSessionMentionNode.ts"
  - "packages/lexical-core/nodes/DateMentionNode.ts"
  - "packages/lexical-core/nodes/MediaNode.ts"
  - "packages/lexical-core/nodes/PullRequestMentionNode.ts"
  - "packages/lexical-core/tests/internal-round-trip.test.ts"
  - "packages/lexical-core/transformers/image.ts"
  - "packages/lexical-core/transformers/index.ts"
  - "packages/lexical-core/transformers/katex.ts"
  - "packages/lexical-core/transformers/video.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "packages/sdk/src/entities/initiatives/initiative.ts"
  - "services/ai-editing-worker/src/markdown/body.test.ts"
severity: user-facing
source: enriched
---

# fix(agents): read documents for agents in lossless internal markdown

[#11011](https://github.com/macro-inc/macro/pull/11011), merged 2026-11-18.

## Symptom

An agent reading and writing back a document could flatten mention chips into plain text.

## Root cause

`LiveMarkdownReader`, collab-surface reads, and task assignment context used external Markdown. Some internal round-trips also lost stored rich nodes.

## Fix

Those agent reads use `LexicalClient::get_agent_markdown` for internal Markdown. The Lexical and editing-worker changes preserve more rich nodes during round-trips.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/outbound/markdown_text/test.rs`, `crates/collab_surface/src/outbound/surface_init/test.rs`, `packages/lexical-core/tests/internal-round-trip.test.ts`, and `services/ai-editing-worker/src/markdown/body.test.ts` cover these reads and round-trips.

## Prior art

None found.
