---
pr: 11951
title: "fix(import): honor explicit Notion page selections"
date: 2026-11-27
area: "import"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "import"
  - "sdk"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agent-reviews/components/import-plan-card.tsx"
  - "apps/web/src/features/agent-reviews/components/import-plan-row.tsx"
  - "apps/web/src/features/agent-reviews/core/import-plan.ts"
  - "apps/web/src/features/agent-reviews/primitives/import-review.test.ts"
  - "apps/web/src/features/agent-reviews/primitives/import-review.ts"
  - "apps/web/src/features/agent-reviews/views/import-review.test.tsx"
  - "apps/web/src/features/agent-reviews/views/import-review.tsx"
  - "apps/web/src/features/agent-reviews/views/persisted-review.test.tsx"
  - "apps/web/src/lib/service-clients/service-agent-reviews/generated/types.ts"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/domain/reviews/drafts.rs"
  - "crates/agent_code_mode/src/domain/reviews/test.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/models/notion_sharing.rs"
  - "crates/import/src/domain/service/notion_workspace.rs"
  - "crates/import/src/domain/service/notion_workspace/plan.rs"
  - "crates/import/src/domain/service/notion_workspace/plan/test.rs"
  - "crates/import/src/domain/service/notion_workspace/start.rs"
  - "crates/import/src/domain/service/notion_workspace/triage.rs"
  - "crates/import/src/domain/service/notion_workspace/triage/test.rs"
  - "crates/import/src/domain/service/notion_workspace/triage_system.md"
  - "crates/import/src/domain/service/tracker_workspace/plan.rs"
  - "crates/import/src/domain/service/workspace/run/test/events.rs"
  - "crates/import/src/inbound/toolset.rs"
  - "crates/import/src/inbound/toolset/test.rs"
  - "docs/agent-guide/setup-cards.md"
  - "packages/sdk/generated/agent-reviews/index.ts"
  - "services/agent_harness_service/src/code_mode/reviews.rs"
severity: user-facing
source: enriched
---

# fix(import): honor explicit Notion page selections

[#11951](https://github.com/macro-inc/macro/pull/11951), merged 2026-11-27.

## Symptom

An explicitly selected Notion page could remain skipped, and the review did not let the owner restore it.

## Root cause

Planning preserved the Skip verdict for exact roots, and the review disabled controls on skipped rows.

## Fix

The import planner changes eligible explicit roots from Skip to Copy while keeping descendant reviews independent. The review allows an explicit override and persists the latest choice before approval takes effect.

## How it was found

The PR records a sanitized planning trace with the selected page skipped.

## Prevention

`crates/import/src/domain/service/notion_workspace/plan/test.rs` and the agent-review import tests cover explicit roots and saved overrides.

## Prior art

None found.
