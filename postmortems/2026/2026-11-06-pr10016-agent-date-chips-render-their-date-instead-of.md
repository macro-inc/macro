---
pr: 10016
title: "fix(markdown): agent date chips render their date instead of \"Unknown Date\""
date: 2026-11-06
area: "markdown"
crates:
  - "lexical-core"
  - "mention_utils"
  - "prompt"
paths:
  - "Cargo.lock"
  - "crates/mention_utils/Cargo.toml"
  - "crates/mention_utils/src/parse.rs"
  - "crates/mention_utils/src/tests.rs"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mentions.rs"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/nodes/DateMentionNode.ts"
  - "packages/lexical-core/tests/date-mention-import.test.ts"
  - "packages/lexical-core/transformers/mentions.ts"
  - "packages/lexical-core/utils/parsers.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): agent date chips render their date instead of "Unknown Date"

[#10016](https://github.com/macro-inc/macro/pull/10016), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

An agent reply wrote a date chip as `<m-date-mention>2026-11-13…</m-date-mention>`: the date itself as the tag body instead of the JSON object. The Markdown importer runs `JSON.parse` on the body, which stops after `2026` ("Unexpected non-whitespace character after JSON at position 4"), so the chip rendered "Unknown Date". Every JSON form the prompt documents (a whole-day local date, a timestamp with offset, UTC) already parsed.

## Fix

- `parseDateMentionBody` (lexical-core) reads the JSON object or a bare ISO 8601 date or timestamp. A bare body is labelled as written ("Nov 13, 2026", "Nov 13, 2026, 3:00 PM"); anything else, including impossible dates, still renders "Unknown Date" and logs. The chip importer and `parseDateMentions` use it.
- `crates/mention_utils` reads the same bare bodies with the same labels, so plain-text rendering (notifications, search) no longer fails the whole message on such a chip.
- The mentions prompt now says the tag body is always the JSON object; its whole-day rule ("bare local calendar date") was the likely source of the bare body.
- Tests cover each documented JSON form, both bare forms, and the Unknown Date cases.

Accepting the bare body is a second spelling of an unambiguous value, not a fallback: the date it carries is exactly what the JSON `date` field would hold. The stale "Send next" text in `docs/agent-guide/ai-chat.md` is already gone on main, so this PR doesn't touch it.

MACRO-4942

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/mention_utils/src/tests.rs`
- `packages/lexical-core/tests/date-mention-import.test.ts`

## Prior art

_not recorded_
