---
pr: 14674
title: "fix(projects): keep a phone project's description at one line limit"
date: 2026-12-08
area: "projects"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/projects/views/mobile/project-description.tsx"
  - "apps/web/src/features/projects/views/mobile/project-workspace.tsx"
  - "postmortems/2026/2026-12-08-pr14674-keep-a-phone-projects-description-at-one-line-limit.md"
severity: user-facing
source: written
---

# fix(projects): keep a phone project's description at one line limit

[#14674](https://github.com/macro-inc/macro/pull/14674), merged 2026-12-08.

## Symptom

On a phone, a collapsed long project description could change height on
every frame, flipping between two line limits (for example 8 and 6, or 7
and 5). The summary, the task list below it, and the Show more button jumped
continuously, so the button could not be tapped. It happened only when the
room left for the description fell between five and eight lines.

## Root cause

`MobileProjectWorkspace` chose the line limit from
`viewport - (summary - description) - heading - …`, with the summary and
the description measured by two separate `createElementSize` observers. When
the description resized, its observer reported first. The description then
wrote a new line limit, and only after that did the summary's observer read
its height, from a layout that already had the new limit. So the pair
disagreed by the description's own change, and that error fed back into the
next limit. Once the result fell inside the 5–8 line band, the limit swung
the other way each frame and never settled. The race arrived with the phone
project page in #10534. It stayed hidden while the rest of the summary was
short enough to pin the limit at 8 lines. #12020 was the first change after
it to grow the phone summary: it put the project's time report there, a
skeleton first and then the figures. That extra height can put a project
into the band. Whether a given project lands there depends on its content,
so this was traced by reading the code, not bisected in the live app.

## Fix

The workspace reads the summary's and the description's heights together,
from one layout, when it computes the room left. Their difference no longer
depends on the description's line limit. The summary's observer still
triggers the recompute.

## How it was found

A user report of the phone project view glitching. It was reproduced in
headless Chromium at 390×844 with the real `MobileProjectDescription` and the
workspace's sizing: before the fix, the limit changed on 59 of 60 frames for
summaries in the band; after it, the limit held across a synced edit,
rotation, and Show more/less.

## Prevention

No automated test. The race lives in the timing of ResizeObserver delivery
in a real browser, and no CI-wired browser suite mounts project views.
Reaching it would take a new suite and a new fixture. Any browser calculation
that subtracts one observed size from another has the same problem: read
both sizes in one layout.

## Prior art

- [#8702](https://github.com/macro-inc/macro/pull/8702): state written inside
  observer delivery makes observed elements lay out again in the same
  delivery and loop.
- [#8174](https://github.com/macro-inc/macro/pull/8174): a composer that
  measured and resized itself during observer delivery looped.
- [#7030](https://github.com/macro-inc/macro/pull/7030): a reading taken while
  Suspense detached the content gave a bad size. Ignore detached readings.
