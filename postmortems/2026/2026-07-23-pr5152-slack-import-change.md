---
pr: 5152
title: "fix(import): slack import change"
date: 2026-07-23
area: "import"
crates:
  - "import"
paths:
  - "crates/import/src/domain/service/prompts.rs"
  - "crates/import/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(import): slack import change

[#5152](https://github.com/macro-inc/macro/pull/5152), merged 2026-07-23.

## Symptom

Workspace import could miss channels during discovery.

## Root cause

`gather_system` in `crates/import/src/domain/service/prompts.rs` required all search calls to use non-empty queries, even for the channel listing tool.

## Fix

The prompt instructs the channel importer to enumerate channels with an explicit empty query and follow pagination. Message search can rank discovered channels, and missing participant details no longer disqualify a channel in the prompt.

## How it was found

_not recorded_

## Prevention

`crates/import/src/domain/service/test.rs` adds a test for the explicit empty query and optional participant details.

## Prior art

None found.
