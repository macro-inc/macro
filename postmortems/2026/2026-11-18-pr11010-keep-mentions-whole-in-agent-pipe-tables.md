---
pr: 11010
title: "fix(lexical-core): keep mentions whole in agent pipe tables"
date: 2026-11-18
area: "lexical-core"
crates:
  - "lexical-core"
paths:
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/tests/channel-mentions.test.ts"
  - "packages/lexical-core/tests/sdk-entry.test.ts"
  - "packages/lexical-core/tests/tables.test.ts"
  - "packages/lexical-core/transformers/tables.ts"
severity: user-facing
source: enriched
---

# fix(lexical-core): keep mentions whole in agent pipe tables

[#11010](https://github.com/macro-inc/macro/pull/11010), merged 2026-11-18.

## Symptom

Agent-generated Markdown tables split person mentions at the pipe in their IDs, rendering raw data or breaking the table.

## Root cause

The table tokenizer treated every pipe as a cell separator, and table cells lacked several paragraph chip and equation transformers.

## Fix

Preserve pipes inside complete mention tags and escaped text in `transformers/tables.ts`. Reuse the inline chips and equation conversions when importing and exporting cells.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/tables.test.ts`, `channel-mentions.test.ts`, and `sdk-entry.test.ts` cover table round trips and mention extraction.

## Prior art

- [#8076](https://github.com/macro-inc/macro/pull/8076): It preserved date mentions in the same table cell conversion.
