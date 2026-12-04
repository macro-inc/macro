---
pr: 9186
title: "fix(agents): give agents the current date so date chips read today"
date: 2026-11-04
area: "agents"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "lexical-core"
  - "lexical-service"
  - "lexical_client"
  - "prompt"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/components/cell-text-editor/cell-mention-dom.ts"
  - "apps/web/src/features/block-spreadsheet/spreadsheet-mentions.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/date-chips.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/date-chips.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/date-chips.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DateMention.tsx"
  - "apps/web/src/lib/core/util/dateMention.test.ts"
  - "apps/web/src/lib/core/util/dateParser.ts"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/model/current_time.rs"
  - "crates/agent_harness/src/domain/model/current_time/test.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/outbound/agent_prompt_composer.rs"
  - "crates/agent_harness/src/outbound/agent_prompt_composer/test.rs"
  - "crates/agent_harness/src/outbound/mod.rs"
  - "crates/agent_harness/src/outbound/primary_calendar_time_zones.rs"
  - "crates/lexical_client/src/parse_markdown.rs"
  - "crates/prompt/src/agent_session.rs"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mentions.rs"
  - "packages/lexical-core/tests/agent-context.test.ts"
  - "packages/lexical-core/utils/agent-context.ts"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/main.rs"
  - "services/lexical-service/src/endpoints/agent-context.test.ts"
  - "services/lexical-service/src/endpoints/agent-context.ts"
severity: user-facing
source: enriched
---

# fix(agents): give agents the current date so date chips read today

[#9186](https://github.com/macro-inc/macro/pull/9186), merged 2026-11-04.

## Symptom

Agent-generated date chips could say Yesterday for the current day.

## Root cause

Agent harness prompts lacked the current date, and the chip parsed whole-day representations as UTC midnight, yielding the previous calendar day in some zones.

## Fix

Stamp prompts through `LexicalAgentPromptComposer` using the available primary calendar time zone and a UTC fallback. Add `parseMentionDate` in `dateParser.ts` and use it in chip rendering to preserve local whole-day dates.

## How it was found

_not recorded_

## Prevention

The harness current-time tests cover a user-date transition at midnight.

## Prior art

None found.
