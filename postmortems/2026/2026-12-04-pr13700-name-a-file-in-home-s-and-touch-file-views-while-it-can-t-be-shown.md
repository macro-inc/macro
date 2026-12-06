---
pr: 13700
title: "fix(drive): name a file in Home's and touch file views while it can't be shown"
date: 2026-12-04
area: "drive"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/components/entity-detail/EntityDetail.tsx"
  - "apps/web/src/components/entity-detail/FileSplitHeader.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "apps/web/src/lib/core/component/PreviewPendingPanel.test.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13700-name-a-file-in-home-s-and-touch-file-views-while-it-can-t-be-shown.md"
severity: user-facing
source: written
---

# fix(drive): name a file in Home's and touch file views while it can't be shown

[#13700](https://github.com/macro-inc/macro/pull/13700).

## Symptom

A file opened from Home whose preview was still being prepared, couldn't be
prepared, or failed to load showed **The preview isn't ready yet**, **Can't
preview this file** or the load error with no name above it. On touch, a view
showing the file beside its list (Drive on a tablet, or Drive's file route
opened directly on a phone) had an empty top bar in the same states: no
title island, no name.

## Root cause

Both headers come from the file's load. Home registers its file breadcrumb
from the loaded file's context, and `EntityDetail` renders the touch file
header (`FileSplitHeader`) the same way; `FileDetailLoadGate` hands the
context over only with loaded data. #13643 gave the gate a host-provided
header for these states, but only Drive's desktop view provided one.

## Fix

Home provides a name-only breadcrumb to the gate's unavailable header, as
Drive does. `EntityDetail` adds the file's icon and name
(`UnloadedFileSplitHeader`) to the host's header wherever it would render the
loaded touch header, reading the host's value so it adds to it instead of
replacing it.

## How it was found

The fix for Drive's desktop view (#13643) noted Home's view had the same gap;
its preview walk found the empty touch top bar.

## Prevention

No unit test: these are compositions of feature views that the web testing
rule keeps out of mocked `.test.tsx` suites. The change was walked on the PR
preview on desktop, tablet and phone. The files agent guide now names every
host of the unavailable header, so a new file-view host checks that it
provides one.

`PreviewPendingPanel.test.tsx` had failed on main since the panel started
reading a query without the test providing a client; PR CI doesn't run web
unit tests, so it went unnoticed. It now renders the panel in a real
`QueryClientProvider`.

## Prior art

- [#13643](https://github.com/macro-inc/macro/pull/13643)
  (`2026-12-04-pr13643-name-a-file-in-the-header-while-its-preview-isn-t-ready.md`):
  the same gap in Drive's desktop view, and the context this change reuses.

Pattern: every view that builds a file's chrome from its load needs its own
answer for the states without a loaded file.
