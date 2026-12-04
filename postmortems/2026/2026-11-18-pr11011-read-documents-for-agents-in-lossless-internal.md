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
source: backfilled
---

# fix(agents): read documents for agents in lossless internal markdown

[#11011](https://github.com/macro-inc/macro/pull/11011), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Agents read Macro documents and write the text back. Several agent reads returned the external markdown target, which writes every mention as plain `@name`. An agent that read a document and called `setContent` with the text it got back turned person, document and date chips into plain text. The internal target is lossless, but it lost some stored rich nodes too.

`document.content()` and `document.contentWithRevision()` disagreed until now: `contentWithRevision()` (the ai-editing-worker `/markdown` read) already returned internal markdown, but `content()` (`/text-content`) returned external markdown.

## Fix

**Agent reads use internal markdown.** `LexicalClient::get_agent_markdown` is the one documented entry point for reads that reach an agent. Three readers switch to it:

| Reader | Agent surface | Before | After |
| --- | --- | --- | --- |
| `documents` `LiveMarkdownReader` (`GET /documents/{id}/text-content`) | SDK `document.content()`, code mode | external | internal |
| `collab_surface` surface markdown (`GET /initiatives/{id}/description`, project read tool) | SDK `initiative.description()`, project tool reads | external | internal |
| `agent_trigger` task brief | task-assignment prompt | external | internal |

These were already internal: SDK `contentWithRevision()`, MCP `ReadContent` (cognition v2), the harness agent-context prompt, and the skills reader.

Routine event content (`scheduled_action` `event_content.rs`) stays external. It is a truncated, read-only excerpt for the condition classifier and the routine program's input, so it is never written back.

**Stored documents round-trip through internal markdown.** `packages/lexical-core` changes what `INTERNAL_TRANSFORMERS` emits in these cases (for the AI-editing team, which reads this format):

1. Date, pull-request and agent-session mentions with no uuid. Loro stores the missing uuid as `null`, so these exported `"mentionUuid":null`, while the same markdown parsed fresh exported no key. The nodes now read a stored `null` as absent, so the key is no longer written. Without this, a write-back saw unchanged blocks as changed and replaced them, which dropped their comment marks.
2. Image and video sizes. A stored `null` `constrainedWidth`/`constrainedHeight` is now read as absent, so `<m-image>`/`<m-video>` no longer write `"constrainedWidth":null,"constrainedHeight":null`.
3. Images with no constrained size. An uploaded image (`srcType` other than `url`, or with an id) now exports `<m-image>{…}</m-image>` instead of ``. The old form dropped `srcType` and `id` and kept only the signed URL, which expires. A plain URL image with no id or size still exports ``.
4. A video inside a paragraph, which is where `<m-video>` import puts it, now exports `<m-video>{…}</m-video>`, also when blank text or a line break sits beside it. Before, it exported nothing. `I_VIDEO` is in the external set too, so external markdown now writes that tag for these videos instead of dropping them, as it already did for top-level videos.
5. A top-level display equation (what the editor's equation insert and `$$` blocks create) now exports `<m-katex-equation>{"equation":…,"inline":false}</m-katex-equation>` instead of its bare LaTeX. The new `I_BLOCK_EQUATION_NODE` writes it and imports a line holding only that tag back to the top level. Equation tags inside prose still import inline through `I_EQUATION_NODE`. It is in `INTERNAL_TRANSFORMERS` and `ALL_TRANSFORMERS`.

The skill reader, which already read internal markdown, now goes through `get_agent_markdown` too.

**Docs.** The SDK agent guidance for documents (shown by

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/11011)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/internal-round-trip.test.ts`
- `services/ai-editing-worker/src/markdown/body.test.ts`

## Prior art

_not recorded_
