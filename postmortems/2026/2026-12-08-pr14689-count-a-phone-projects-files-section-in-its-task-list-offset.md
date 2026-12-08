---
pr: 14689
title: "fix(projects): count a phone project's Files section in its task list offset"
date: 2026-12-08
area: "projects"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/projects/views/mobile/project-workspace.tsx"
  - "postmortems/2026/2026-12-08-pr14689-count-a-phone-projects-files-section-in-its-task-list-offset.md"
severity: user-facing
source: written
---

# fix(projects): count a phone project's Files section in its task list offset

[#14689](https://github.com/macro-inc/macro/pull/14689), merged 2026-12-08.

## Symptom

On a phone with `enable-project-folders` on, scrolling a project's long task
list left a blank band at the top of the screen, about as tall as the Files
section, and revealing a task scrolled it that far below where it belonged.

## Root cause

`MobileProjectWorkspace` tells the task list's virtualizer where its rows
start in the page's scroller (`scrollStart`) as the summary's height plus the
Tasks heading's. That was right in #10534, when the Tasks heading came right
after the summary. #13678 put the phone Files section between them without
adding its height. The virtualizer then placed its window of rows one Files
section higher than the rows really are, so once the gap passed its 240px
buffer the top of the screen had no rows mounted.

## Fix

The Files section is wrapped in a measured element, 0 high when the flag hides
it, and its height is added to `scrollStart`.

The description's room, the other sum from #10534, is unchanged. It reserves
the Tasks heading and 24px, and the Files heading is just as tall, so with
the section shown the Files heading peeks instead, as intended. Subtracting
the whole section was tried and dropped: with a few files the description
sat at its five-line minimum, and it re-clamped as the list loaded or a
subfolder opened. A comment on the room now says so.

## How it was found

Code reading while fixing #14674. A temporary headless page with the real
`ListViewport` under a 400px block showed a 360–376px blank band after
scrolling into the rows, and `scrollToIndex` landing 396px low, with the old
offset; both were 0 with the new one, as they are with the flag off.

## Prevention

No automated test: no CI-wired browser suite mounts project views, a new one
would be a new suite, and a unit test cannot measure layout. The comment on the
measured wrapper and the room's comment name the Files section, so the next
block added above the Tasks heading has a place to be counted.

## Prior art

- [#14674](https://github.com/macro-inc/macro/pull/14674): the description's
  room must read every height from one layout, or the limit oscillates.
- [#13674](https://github.com/macro-inc/macro/pull/13674): a virtualized
  list's start offset must come from the measured sizes of everything above
  it, kept current as that content mounts or resizes.
