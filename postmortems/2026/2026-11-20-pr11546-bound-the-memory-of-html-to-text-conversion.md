---
pr: 11546
title: "fix(email): bound the memory of HTML-to-text conversion"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_e2e"
  - "email_utils"
paths:
  - "crates/email/src/domain/service/signature.rs"
  - "crates/email_e2e/tests/search.rs"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/body_parsed.rs"
  - "crates/email_utils/src/body_parsed/test.rs"
  - "crates/email_utils/tests/text_conversion_memory.rs"
severity: user-facing
source: backfilled
---

# fix(email): bound the memory of HTML-to-text conversion

[#11546](https://github.com/macro-inc/macro/pull/11546), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The email pubsub workers were being killed for running out of memory a minute or two after they started, so email sync ran on a fraction of its workers.

The cause was HTML-to-text conversion in `email_utils::body_parsed`. Every Outlook message read (`normalize` and its `reply_snippet`) and every parsed Gmail body (`compute_body_parsed`) goes through it, and it ran html2text at an unbounded width (`usize::MAX`). html2text lays tables out in columns and pads every row to its columns' width. With no limit, a column is as wide as its longest cell, so one long cell (a paragraph, an unbroken URL) above many short rows costs rows × longest cell. Locally, 80 KB of such HTML peaks at 140 MB, and 200 KB at 5.7 GB. A message shaped like that ran the worker that read it out of memory. When its 3-minute lease expired, the next worker read it and died the same way, because a crash records no failed attempt.

Bounding the width alone was not enough. Probing html2text found three more ways for one body to cost hundreds of megabytes or more:
- With overflow allowed, a wide table widens its sibling content.
- `colspan` widens tables nested in a cell.
- html2text copies a table's column widths into every row, so many rows below one very wide row cost rows × columns. 216 KB of sanitized HTML peaks at 1.1 GB.
- `rowspan` and `colspan` make html2text add filler cells and columns the HTML never wrote. 32 KB peaks near 2 GB.
- Each quote, list, definition or heading level prefixes every line inside it, so output grows with lines × depth × prefix width. An ordered list's prefix is as wide as its largest number: 64 levels of lists starting at a 19-digit number peak near 450 MB in 512 KiB. At a bounded width it is worse: past the width, the innermost text wraps every few characters and each short line carries the whole prefix. There, 132 KB of nested quotes peaks at 276 MB.

## Fix

```
parse once ──► drop cell spans, count rows × widest row per table, ──► > 1,000,000 cells ──► no text
   │           measure prefix width                                    or > 128 prefix columns?
   └─ first 512 KiB of HTML                                                │ no
                                                                           ▼
                                     render in raw mode, wider than any line: cells stacked
                                     in reading order, no column layout, no padding
```

Peak memory is then set by html2text's document tree: about 100 bytes per byte of HTML for ordinary markup, up to about 500 for markup made almost entirely of tags. The 512 KiB read limit caps that near 250 MB.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/search.rs`
- `crates/email_utils/tests/text_conversion_memory.rs`

## Prior art

_not recorded_
