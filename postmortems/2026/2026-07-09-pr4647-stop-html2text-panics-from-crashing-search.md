---
pr: 4647
title: "fix(email): stop html2text panics from crashing search indexing workers"
date: 2026-07-09
area: "email"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/email_utils/Cargo.toml"
  - "rust/cloud-storage/email_utils/src/body_parsed.rs"
  - "rust/cloud-storage/email_utils/src/body_parsed/test.rs"
  - "rust/cloud-storage/workspace-hack/Cargo.toml"
severity: user-facing
source: backfilled
---

# fix(email): stop html2text panics from crashing search indexing workers

[#4647](https://github.com/macro-inc/macro/pull/4647), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Prod SPS workers crash-loop with a `capacity overflow` panic whenever an email's HTML contains a table rowspan overhanging the last row: html2text 0.15 underflows `tot_width` (text_renderer.rs:1929), wraps to `usize::MAX` in release, and `BorderHoriz::new` explodes. Each panic kills the up-to-10 messages sharing the worker batch, which is how ~130k email messages ended up in the search-event DLQ. Upgrades html2text to 0.16 (underflow fixed upstream, verified by 500k-iteration fuzz) and wraps the conversion in `catch_unwind` so remaining html2text panics (`rowspan="0"` divide-by-zero is still unfixed upstream) degrade to an unparseable body instead of crashing the worker.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
