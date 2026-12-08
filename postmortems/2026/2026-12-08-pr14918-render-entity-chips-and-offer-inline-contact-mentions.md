---
pr: 14918
title: "fix(databases): render entity chips and offer inline contact mentions"
date: 2026-12-08
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/database-mentions.tsx"
  - "apps/web/src/features/database/components/grid-cell.preview.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/tests/ui/database/contact-mentions.browser.e2e.ts"
  - "apps/web/tests/ui/database/contact-mentions.html"
  - "apps/web/tests/ui/database/contact-mentions.tsx"
  - "apps/web/tests/ui/database/vite.config.ts"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: written
---

# fix(databases): render entity chips and offer inline contact mentions

[#14918](https://github.com/macro-inc/macro/pull/14918).

## Symptom

Multi-value entity fields displayed IDs in both the grid and row details.
Database text could display stored CRM contact mentions, but its picker did
not offer those contacts.

## Root cause

The shared cell renderer's chip branch applied only to scalar references.
Multi-value fields fell through to the formatter, which joins the decoded
IDs. The deferred preview also displayed raw IDs for multi-value references.
The text editor's source list omitted CRM search. The existing encoder
already recognized picked contact records.

## Fix

Resolve each list entry through the host's existing entity chip renderer in
live and deferred cells. Enable contact search for typed terms in the text
editor, reuse the inline encoding, and infer a reference only when the
active search occupies the entire draft.

## How it was found

Reproduced both views and the text picker in Chromium with synthetic rows.
Single-value reference fields rendered names in the same fixture. Tracing
the shared cell renderer and mention picker explained the difference.

## Prevention

Component coverage exercises ordered resolution, deferred previews, and
read-only behavior. The database browser suite selects a real picker result
and checks inline insertion and standalone type inference.

## Prior art

- [#12067](https://github.com/macro-inc/macro/pull/12067) resolved multi-select
  values by type after raw IDs leaked into their display.
- [#7765](https://github.com/macro-inc/macro/pull/7765) kept reference previews
  mounted across unchanged refreshes.
- [#9390](https://github.com/macro-inc/macro/pull/9390) preserved CRM contact
  identity in contact search and mention selection.
