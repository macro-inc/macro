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
source: backfilled
---

# fix(import): stop promising to start a plan once it is ready

[#11894](https://github.com/macro-inc/macro/pull/11894), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

While an import plan was still being made, the import tools told the agent to ask "Should I kick it off once it's ready?" and to approve on a yes. Nothing could keep that promise:

- **A yes during planning approves nothing.** `DecideReview` refuses it, because the plan doesn't exist yet.
- **The ready event can't approve either.** When the plan becomes ready, the only thing that runs is an `import.planned` system turn, which has no acting user and so cannot approve.
- **So the agent said nothing.** It replied `<noop/>` instead of saying the plan was ready, and the owner had to notice and approve on the card.

## Fix

- **No deferred offer.** None of the places that brief the agent offer to start a plan "once it's ready" any more, and they tell it not to call `DecideReview` while planning. Those places are the planning-in-background results and tool descriptions for Notion, Linear and Jira, the `PresentReview` description, and the code-mode prompt. The user approves on the card once the plan is ready, or asks again then.
- **Refusal wording:** the card shows the owner "This plan isn't ready to approve yet, so nothing was started. Approve it once it's ready." `DecideReview` adds the agent's part: nothing was approved or queued, and it must not promise to start the plan later.
- **Ready plans are announced:** an `import.planned` turn tells the agent to say in one plain sentence that the plan is ready, with its numbers, and never to approve or call `DecideReview` in that turn. Nothing in that turn can approve: the chat route refuses system turns, and the card's HTTP route refuses program runs. The guidance is left out when the same batch already holds a decision for that review.
- **`macro_internal` briefing:** the instructions used without code mode now ask "Should I kick it off?" only once a plan is ready.
- **Approval rule:** the harness approval rule (the plan is ready and still held by this review) is now `plan_approvable`, with a test.
- **Docs:** the agent guide, the notifications design doc and the crates' `AGENTS.md` describe the rule.

Tests:
- **New coverage:** these were written first and failed before the change:
  - the planning, `PresentReview`, briefing, refusal and `import.planned` wording;
  - the guidance being left out when the batch already decided the review;
  - the `DecideReview` mapping that adds the agent's part.
- **Guards on existing behaviour:** these passed before the change.
  - `plan_approvable` pins the approval rule.
  - A DB test shows an approval sent during planning never reaches the ready plan or a plan made again later (refused with `NothingLeft`).
  - The new domain test, which steps an early yes through to a yes once ready, mostly restates existing tests. What it adds is the refusal text and the conflict on a second submit.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/import-jobs/components/import-jobs-tray.test.tsx`
- `apps/web/src/features/import-jobs/core/import-job.test.ts`
- `apps/web/src/features/import-jobs/primitives/import-jobs.test.ts`

## Prior art

_not recorded_
