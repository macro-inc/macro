---
pr: 5710
title: "fix(docs): repair MCP tool page generator and gate it in CI"
date: 2026-08-18
area: "docs"
crates:
  - "docs"
paths:
  - ".github/workflows/docs-check.yml"
  - "apps/docs/AI/mcp/tools/bash-code-execution.mdx"
  - "apps/docs/AI/mcp/tools/bulk-set-entity-property-options.mdx"
  - "apps/docs/AI/mcp/tools/content-search.mdx"
  - "apps/docs/AI/mcp/tools/create-document.mdx"
  - "apps/docs/AI/mcp/tools/create-import-entity.mdx"
  - "apps/docs/AI/mcp/tools/create-project.mdx"
  - "apps/docs/AI/mcp/tools/create-tag.mdx"
  - "apps/docs/AI/mcp/tools/delete-import-entity.mdx"
  - "apps/docs/AI/mcp/tools/delete-tag.mdx"
  - "apps/docs/AI/mcp/tools/display-results.mdx"
  - "apps/docs/AI/mcp/tools/edit-document.mdx"
  - "apps/docs/AI/mcp/tools/edit-tag.mdx"
  - "apps/docs/AI/mcp/tools/get-company.mdx"
  - "apps/docs/AI/mcp/tools/get-entity-properties.mdx"
  - "apps/docs/AI/mcp/tools/get-thread.mdx"
  - "apps/docs/AI/mcp/tools/import-notion-page.mdx"
  - "apps/docs/AI/mcp/tools/index.mdx"
  - "apps/docs/AI/mcp/tools/list-companies.mdx"
  - "apps/docs/AI/mcp/tools/list-entities.mdx"
  - "apps/docs/AI/mcp/tools/list-import-entities.mdx"
  - "apps/docs/AI/mcp/tools/list-inboxes.mdx"
  - "apps/docs/AI/mcp/tools/list-labels.mdx"
  - "apps/docs/AI/mcp/tools/list-notifications.mdx"
  - "apps/docs/AI/mcp/tools/list-skills.mdx"
  - "apps/docs/AI/mcp/tools/list-tags.mdx"
  - "apps/docs/AI/mcp/tools/list-team-members.mdx"
  - "apps/docs/AI/mcp/tools/load-tools.mdx"
  - "apps/docs/AI/mcp/tools/mark-notifications-done.mdx"
  - "apps/docs/AI/mcp/tools/mark-notifications-seen.mdx"
  - "apps/docs/AI/mcp/tools/move-to-project.mdx"
  - "apps/docs/AI/mcp/tools/name-search.mdx"
  - "apps/docs/AI/mcp/tools/read-call-record.mdx"
  - "apps/docs/AI/mcp/tools/read-channel-message-context.mdx"
  - "apps/docs/AI/mcp/tools/read-channel-messages.mdx"
  - "apps/docs/AI/mcp/tools/read-channel-thread.mdx"
  - "apps/docs/AI/mcp/tools/read-chat.mdx"
  - "apps/docs/AI/mcp/tools/read-content.mdx"
  - "apps/docs/AI/mcp/tools/read-metadata.mdx"
  - "apps/docs/AI/mcp/tools/read-project.mdx"
  - "apps/docs/AI/mcp/tools/read-thread.mdx"
  - "apps/docs/AI/mcp/tools/rename-document.mdx"
  - "apps/docs/AI/mcp/tools/search-skills.mdx"
  - "apps/docs/AI/mcp/tools/search-tools.mdx"
  - "apps/docs/AI/mcp/tools/self-knowledge.mdx"
  - "apps/docs/AI/mcp/tools/send-channel-message.mdx"
  - "apps/docs/AI/mcp/tools/send-email.mdx"
  - "apps/docs/AI/mcp/tools/set-entity-property.mdx"
  - "apps/docs/AI/mcp/tools/subagent.mdx"
  - "apps/docs/AI/mcp/tools/text-editor-code-execution.mdx"
  - "apps/docs/AI/mcp/tools/update-thread-labels.mdx"
  - "apps/docs/AI/mcp/tools/web-fetch.mdx"
  - "apps/docs/AI/mcp/tools/web-search.mdx"
  - "apps/docs/config/tool-pages.json"
  - "apps/docs/docs.json"
  - "apps/docs/scripts/generate-mcp-tool-pages.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/docs_check.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/mod.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
severity: user-facing
source: enriched
---

# fix(docs): repair MCP tool page generator and gate it in CI

[#5710](https://github.com/macro-inc/macro/pull/5710), merged 2026-08-18.

## Symptom

The MCP documentation listed only 17 of 51 tools after its generator crashed.

## Root cause

The script `apps/docs/scripts/generate-mcp-tool-pages.ts` could not process the current `tools.json` schema.

## Fix

Repair the generator and refresh the tool pages and navigation. Add the `Docs Check` workflow and its xtask source to catch generated-page drift.

## How it was found

_not recorded_

## Prevention

Add `.github/workflows/docs-check.yml` to regenerate the MCP documentation on relevant PRs and fail when generated files differ.

## Prior art

None found.
