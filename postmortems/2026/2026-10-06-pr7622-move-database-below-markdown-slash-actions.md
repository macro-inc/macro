---
pr: 7622
title: "fix(editor): move Database below Markdown slash actions"
date: 2026-10-06
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/actions.ts"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(editor): move Database below Markdown slash actions

[#7622](https://github.com/macro-inc/macro/pull/7622), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Move Database from the first entry to the end of the shared slash-menu actions, so Normal Text, headings, and the other Markdown options appear first in docs, channel messages, and thread replies. Database remains searchable with `/database`.

Update the document and channel agent guides to describe the ordering.

Validation:
- `just check` passed.
- Existing `available-actions.test.ts` suite passed (3 tests).
- `git diff --check` passed.
- Browser verification attempted, but local app startup failed to load the dynamically imported `src/routes/pages.tsx` module, so the menu could not be exercised in the browser.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
