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
source: backfilled
---

# fix(import): honor explicit Notion page selections

[#11951](https://github.com/macro-inc/macro/pull/11951), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

A readable Notion page could stay skipped even when selected as an exact
import root. The review checkbox was disabled for skipped pages, so the
owner could approve the import but could not add the page back. See the
[sanitized skip trace](#skip-trace).

## Fix

- Convert Skip to Copy for exact page roots. Keep Hand verdicts and
  reasons, and triage descendants independently.
- Let the owner select a skipped Notion page in the review and persist
  that Copy choice before claiming writes. Retain the latest draft when
  the owner changes a choice and immediately approves.
- Route repeat requests for discarded pages through a fresh scoped
  review. Approval is still required before writing.
- Record counts and outcomes for explicit roots and review overrides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-reviews/primitives/import-review.test.ts`
- `apps/web/src/features/agent-reviews/views/import-review.test.tsx`
- `apps/web/src/features/agent-reviews/views/persisted-review.test.tsx`

## Prior art

_not recorded_
