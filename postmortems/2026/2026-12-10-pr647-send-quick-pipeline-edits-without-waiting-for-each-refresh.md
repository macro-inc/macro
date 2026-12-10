---
pr: 647
title: "fix(crm): send quick pipeline edits without waiting for each refresh"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/primitives/table-controller.test.ts"
  - "apps/web/src/features/database/primitives/table-controller.ts"
  - "apps/web/tests/functional/database-cell-saving.spec.ts"
  - "apps/web/tests/functional/database-cell-saving/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr647-send-quick-pipeline-edits-without-waiting-for-each-refresh.md"
severity: user-facing
source: written
---

# fix(crm): send quick pipeline edits without waiting for each refresh

[#647](https://github.com/macro-inc/macro-internal/pull/647).

## Symptom

In a pipeline table, several quick edits saved one by one, each sent only after the previous edit's read of the rows had returned. On dev, with rows reads held to 7 s, the third of three edits made a second apart was sent 14 s after it was made; dev's rows reads then took 17–49 s, so a burst of edits could take minutes to send, and the page asked before every reload until each one was. Nothing was lost.

## Root cause

The table controller, shared by pipelines and Macro database tables, ran each save as one task on its write queue: the write, then the read of the rows after it. The queue takes one task at a time, so the next edit waited for the previous edit's read as well as its write. The next write needs only the previous write's version, which the write answer carries, so the read added nothing to it.

## Fix

A save's task on the queue ends when its write is answered, so the next edit goes out then. The save reads the rows back after leaving the queue and still resolves, and is announced, once that read is done, so callers keep their timing. A write answered while a read is out waits for one more read, which every write answered before it starts shares, so a burst of edits makes at most one read in flight and one queued. Each save's wait is its own span; a save that shares a read records that read's trace. Writes now overlap reads of the same pipeline, which no longer turns an edit into a busy error since #639 stopped reads from holding the pipeline.

## How it was found

The dev walk of #628 sent three Stage edits a second apart with rows reads held and saw the second and third sent only after each previous read returned.

## Prevention

A unit test holds the first read and checks that all three edits are sent, that the two later edits share one read, and that each save resolves only after a read that covers it; it times out on the old controller. A browser test on the cell-saving test page holds reads and checks three renames are all sent while their cells stay dimmed, and fails with one write sent on the old controller.

## Prior art

- #628 (keep a pipeline edit until it is saved or shown as failed): held the page until each edit was sent; it found this wait and left it out.
- #639 (let pipeline edits save while reads of the pipeline are out): removed the read locks that would have made a write overlapping a read fail as busy.
- #635 (mark saving table cells and refocus a failed edit's cell): the cell's saving mark, which still lasts until the read back.
- #7994 (open drafts immediately and avoid refresh races): the earlier case of a post-write read holding up the next step, and of newest-wins refreshes.
- #14755 (report busy pipeline view saves as retryable): pipeline writes refused as busy while reads held the pipeline.
- #7411 (trace read causes and refresh failures): the after-write read reason and its span, kept here.
