---
pr: 4188
title: "fix: auto retry the DO init step"
date: 2026-06-18
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/documents/src/outbound/markdown_init.rs"
severity: user-facing
source: enriched
---

# fix: auto retry the DO init step

[#4188](https://github.com/macro-inc/macro/pull/4188), merged 2026-06-18.

## Symptom

Markdown snapshot initialization stopped after its first sync service error.

## Root cause

In `documents/src/outbound/markdown_init.rs`, the initialization task made one call to `initialize_from_snapshot` and logged any failure.

## Fix

Try initialization up to three times with a one-second delay between failures. Return immediately on success and log a terminal error when all attempts fail.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
