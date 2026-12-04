---
pr: 8763
title: "fix(mentions): give database, form, skill, routine and agent session chips the unavailable card"
date: 2026-10-24
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/DocumentPreview.test.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.tsx"
  - "apps/web/src/lib/queries/preview/failed-read.ts"
  - "apps/web/src/lib/queries/preview/fetchers.ts"
  - "apps/web/src/lib/queries/preview/index.ts"
  - "apps/web/src/lib/queries/preview/tests/failed-read.test.ts"
  - "apps/web/src/lib/queries/preview/tests/routine-fetcher.test.ts"
  - "apps/web/src/lib/queries/storage/system-skills.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(mentions): give database, form, skill, routine and agent session chips the unavailable card

[#8763](https://github.com/macro-inc/macro/pull/8763), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

#8757 made deleted or inaccessible document, channel and calendar chips open a worded card on click and a sheet on tap. The other chip types still behaved the old way:

- **Database and form chips** read "Database unavailable" / "Form unavailable" and did nothing on click or tap. They didn't say whether the item was deleted or hidden.
- **A deleted skill's card** said "This document was deleted or doesn't exist.".
- **Routine chips** never showed a state. A deleted routine opened a view reading "Unable to load routine. Please try again.".
- **Agent session chips** read "Deleted agent session" / "Private agent session" but did nothing on click or tap.

## Fix

All of them now follow #8757: a `Deleted` or `No Access` state, a card on click, a bottom sheet on tap, and card wording for the type ("This routine was deleted or doesn't exist.", "You don't have access to this database", and so on).

- **`UnavailableMention`** (`DocumentMention.tsx`): a small chip for a database, form or routine reference that is gone or hidden. It shows the `Deleted` / `No Access` label, keeps the item's card open on click (`keepOpenOnTriggerPress`, as #8757's chips do), opens `DocumentPreviewSheet` on touch, and never opens the item. It is its own component rather than the document chip, so readable database, form and routine chips render exactly as before.
- **Database and form chips:** unchanged while their detail loads or succeeds. When the detail read fails before anything loaded they render `UnavailableMention`: not found or gone reads `Deleted`, anything else `No Access`. A chip that loaded keeps its chip through a failed refetch unless the failure says the item is gone.
- **`failedReadAccess`** (`queries/preview/failed-read.ts`): one classifier for a failed read, used by the database, form and routine preview fetchers and by the chips, so a chip and its card always agree (the forms service names a missing form in its refusal body, which only the form fetcher used to read).
- **Routine chips:** the preview batch gains a routine fetcher (`fetchRoutinePreviews`, from the routine's own read; 404 maps to deleted, any other failure to no access, as the other fetchers do). A routine chip keeps its saved-name link while the preview loads or reports access, and switches to `UnavailableMention` once the routine is gone or hidden. A routine mentioned in the last minute keeps its link through a missing preview, the same grace document chips have. Chips under `skipPreviewFetch` keep the link.
- **Agent session chips** (`AgentSessionMention.tsx`): keep their own labels, and now open the same card (desktop) or sheet (touch) when the session is private or deleted. Enter on a selected one does too.
- **Card nouns** (`DocumentPreview.tsx`): skill, task and snippet references are documents underneath. Their cards now name their kind ("This skill was deleted…") instead of "document"; CSV still reads as a document.
- **Tests:** unit tests for the routine fetcher and `failedReadAccess`, and card wording for each type in `DocumentPreview.test.tsx`. The backend-free browser fixture `decorator/browser-test/unavailable-mention` now covers deleted and hidden databases, forms and routines, a deleted skill, deleted and private agent sessions, and a database whose refetch failed, on desktop and at phone width with touch. Its Enter check now selects the chip as a node in a real, editable Lexical composer and presses Enter, which folds in the nitpick from #8757's last review. `routine-mention` gets a query client and a readable routine preview, since routine chips now read one, and `systemSkillsQueryOptions` is exported so the fixture can seed the sy

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/8763)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/DocumentPreview.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.tsx`
- `apps/web/src/lib/queries/preview/tests/failed-read.test.ts`
- `apps/web/src/lib/queries/preview/tests/routine-fetcher.test.ts`

## Prior art

_not recorded_
