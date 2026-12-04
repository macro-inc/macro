---
pr: 13643
title: "fix(drive): name a file in the header while its preview isn't ready or failed"
date: 2026-12-04
area: "drive"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13643-name-a-file-in-the-header-while-its-preview-isn-t-ready.md"
severity: user-facing
source: written
---

# fix(drive): name a file in the header while its preview isn't ready or failed

[#13643](https://github.com/macro-inc/macro/pull/13643), merged 2026-12-04.

## Symptom

In Drive's desktop file view, a Word file whose preview was still being
prepared or couldn't be prepared showed a gray placeholder in the header
where its name belongs, above **The preview isn't ready yet** or **Can't
preview this file**. A file that failed to load did the same.

## Root cause

The header's breadcrumb for the open file comes from the file's load
(`FileDetailLoadGate` hands it to the detail's children only with loaded
data). A pending, failed or errored load never hands anything over, so the
breadcrumb outlet showed its loading skeleton for as long as the panel stayed.

## Fix

The gate renders a header its host provides (`FileDetailUnavailableHeader`)
beside the pending, failed and load-error panels, and beside a loaded file
whose viewer threw. Drive provides the name-only breadcrumb it already uses
for the files above the current one, only for entries that open in a file
view; the gate clears it for what a loaded file renders, so a nested file
view adds no second breadcrumb.

## How it was found

A dev check of the failed-preview work: the panels were right, the header
above them was a placeholder.

## Prevention

`FileDetail.test.tsx` checks that the host's header shows beside each of the
panels and a viewer that threw, is left to the file once it loads, and is
not used by a file view nested in the loaded file. Home's file view still
shows no name beside these panels; it can provide a header through the same
context.

## Prior art

- [#11282](https://github.com/macro-inc/macro/pull/11282)
  (`2026-11-18-pr11282-record-a-document-open-from-its-drive-detail-view.md`):
  another gap where `FileDetailLoadGate` did less than the block path for the
  same file.
- [#12804](https://github.com/macro-inc/macro/pull/12804)
  (`2026-12-01-pr12804-say-a-preview-isn-t-ready-and-offer-the-word.md`):
  added the pending panel to the gate.

Pattern: Drive's file view builds its chrome from the loaded file, so every
state without a loaded file needs its own answer for the header.
