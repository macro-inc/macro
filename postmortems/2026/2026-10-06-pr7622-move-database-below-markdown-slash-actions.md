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
source: enriched
---

# fix(editor): move Database below Markdown slash actions

[#7622](https://github.com/macro-inc/macro/pull/7622), merged 2026-10-06.

## Symptom

Database appeared before the basic markdown options in the slash menu for documents and channel composers.

## Root cause

The `database-query` entry was at the beginning of the shared actions array in `LexicalMarkdown/plugins/actions/actions.ts`.

## Fix

Move the Database entry to the end of the shared actions array. Keep it available through slash-menu search.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
