---
pr: 503
title: "fix(markdown): post a comment on the first Enter"
date: 2026-12-09
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/flush.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/flush.test.ts"
severity: user-facing
source: written
---

# fix(markdown): post a comment on the first Enter

[#503](https://github.com/macro-inc/macro-internal/pull/503).

## Symptom

Posting a new comment on a markdown document sometimes took two presses of
Enter. The first press emptied the composer and put the text back with the
caret at its start; the second press posted it.

## Root cause

Before a new comment's mark is published, `FLUSH_COLLABORATION_COMMAND` in
`CollabProvider.tsx` writes the editor's whole state to Loro, then calls
`walSyncer.flush()` and reports success only if the WAL has no undelivered
entries. A write that changes anything (a full write compares every block, so
it corrects, for example, a stale stored `searchText`) appends an update to
the WAL, and the WAL queues that update for sending only after its IndexedDB
write lands. `flush()` ran before that, sent nothing, and the summary then
found the new entry undelivered. The flush reported failure, the publish was
refused, and the composer restored the draft. By the second Enter the update
had been delivered and the state written again had no diff, so it passed.

## Fix

The flush now calls `flushPending()`, which waits for appends still being
stored before flushing, through a small `deliverEditorState` helper in
`flush.ts`.

## How it was found

Code reading from the composer's failed-send restore back through the comment
publish path to the flush command.

## Prevention

`flush.test.ts` runs `deliverEditorState` against a real `WALSyncer` whose
write appends without awaiting the store, as the sync engine does. It fails
with the old `flush()` call.

## Prior art

None found. The `prior-art` subagent found no earlier fix of this bug;
[#11407](https://github.com/macro-inc/macro/pull/11407) and
[#4707](https://github.com/macro-inc/macro/pull/4707) fixed other ways the
composer's caret moved to the start.
