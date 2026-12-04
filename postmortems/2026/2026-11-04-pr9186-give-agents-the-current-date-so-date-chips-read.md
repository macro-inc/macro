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
source: backfilled
---

# fix(agents): give agents the current date so date chips read today

[#9186](https://github.com/macro-inc/macro/pull/9186), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Agent-written date chips showed "Yesterday" for today. Two causes:

- Agent sessions are never told the date, so the model guesses it.
- When a model writes a whole day as `2026-09-24` or `2026-09-24T00:00:00Z`, the chip parses it with `new Date`, which gives UTC midnight. West of Greenwich that is the evening before, so the chip shows "Yesterday".

The legacy channel bot already added a `<current_time>` block from the user's primary calendar. The agent-harness path that now handles agent sessions never had one.

## Fix

- **Harness:** `LexicalAgentPromptComposer` now stamps every composed prompt with the current time. It uses the sender's primary calendar time zone, then the owner's, and falls back to UTC. The zone comes through a new `UserTimeZones` port, backed by `PrimaryCalendarTimeZones` over the calendar read service. `CurrentTime` formats the timestamp and has unit tests, including a case that crosses midnight.
- **Agent context:** `/agent-context` accepts `currentTime`, and lexical-core renders it as `<current_time iso=… time_zone=…>`. Its note tells the model to resolve relative dates from it, to write a whole-day chip as a bare local date, and to write a timed chip as an ISO timestamp with the offset.
- **Prompt:** the mention rules and the agent-session preamble now ask for those chip formats and name `<current_time>` as today's date.
- **Web:** `parseMentionDate` reads a bare `YYYY-MM-DD` as that local calendar day. Document, spreadsheet, and cell-editor date chips use it, so a whole-day chip reads correctly in every zone, including chips written before this change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/date-chips.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/date-chips.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/date-chips.tsx`
- `apps/web/src/lib/core/util/dateMention.test.ts`
- `packages/lexical-core/tests/agent-context.test.ts`
- `services/lexical-service/src/endpoints/agent-context.test.ts`

## Prior art

_not recorded_
