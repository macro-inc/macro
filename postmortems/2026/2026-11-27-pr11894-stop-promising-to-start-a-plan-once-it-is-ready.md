---
pr: 11894
title: "fix(import): stop promising to start a plan once it is ready"
date: 2026-11-27
area: "import"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "agent_runtime_protocol"
  - "import"
  - "prompt"
  - "web"
paths:
  - "apps/web/src/features/import-jobs/components/import-jobs-tray.test.tsx"
  - "apps/web/src/features/import-jobs/components/import-jobs-tray.tsx"
  - "apps/web/src/features/import-jobs/core/import-job.test.ts"
  - "apps/web/src/features/import-jobs/core/import-job.ts"
  - "apps/web/src/features/import-jobs/primitives/import-jobs.test.ts"
  - "apps/web/src/lib/i18n/locales/en/import-jobs.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/SKILL.md"
  - "crates/agent_code_mode/src/domain/reviews.rs"
  - "crates/agent_code_mode/src/domain/reviews/test.rs"
  - "crates/agent_code_mode/src/inbound/reviews.rs"
  - "crates/agent_code_mode/src/inbound/reviews/test.rs"
  - "crates/agent_runtime_protocol/AGENTS.md"
  - "crates/agent_runtime_protocol/src/domain/notification.rs"
  - "crates/agent_runtime_protocol/src/domain/notification/test.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/service/workspace/run/test.rs"
  - "crates/import/src/inbound/toolset/import_from_notion.rs"
  - "crates/import/src/inbound/toolset/import_from_notion/test.rs"
  - "crates/import/src/inbound/toolset/import_from_tracker.rs"
  - "crates/import/src/inbound/toolset/import_from_tracker/test.rs"
  - "crates/prompt/src/user_tools/code_mode.md"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/setup-cards.md"
  - "docs/design/agent-session-notifications.md"
  - "services/agent_harness_service/src/code_mode/reviews.rs"
  - "services/agent_harness_service/src/code_mode/reviews/test.rs"
  - "services/agent_harness_service/src/internal_mcp.rs"
  - "services/agent_harness_service/src/internal_mcp/test.rs"
severity: user-facing
source: enriched
---

# fix(import): stop promising to start a plan once it is ready

[#11894](https://github.com/macro-inc/macro/pull/11894), merged 2026-11-27.

## Symptom

The agent could promise to start an import after planning, but early approval did nothing and the ready turn could stay silent.

## Root cause

Import tools suggested deferred approval even though `DecideReview` required a ready plan. The system turn for `import.planned` had no acting user to approve.

## Fix

Remove the deferred approval offer from the import tools and prompts. Clarify that early approval starts nothing, and have the ready notification announce the plan for the user to approve.

## How it was found

_not recorded_

## Prevention

Add planning and ready approval cases in `agent_harness_service/src/code_mode/reviews/test.rs` and update `internal_mcp/test.rs` and import tray coverage.

## Prior art

- [#11809](https://github.com/macro-inc/macro/pull/11809): Earlier import review handling tied approval to a ready plan.
