---
pr: 9379
title: "fix(notifications): show mentions by name in agent session alerts"
date: 2026-11-02
area: "notifications"
crates:
  - "mention_utils"
  - "model_notifications"
paths:
  - "crates/mention_utils/src/parse.rs"
  - "crates/mention_utils/src/tests.rs"
  - "crates/model_notifications/src/metadata.rs"
  - "crates/model_notifications/src/metadata/test.rs"
severity: user-facing
source: enriched
---

# fix(notifications): show mentions by name in agent session alerts

[#9379](https://github.com/macro-inc/macro/pull/9379), merged 2026-11-02.

## Symptom

Agent session push alerts showed raw mention tags instead of display names.

## Root cause

`agent_excerpt` flattened and truncated the original Markdown without the mention formatter used by channel alerts.

## Fix

`model_notifications` formats agent prose with `PlainTextFormatter` before truncation. `ParsedXmlText::parse_lenient` accepts ordinary angle brackets while still decoding valid mention tags.

## How it was found

_not recorded_

## Prevention

`crates/mention_utils/src/tests.rs` and `crates/model_notifications/src/metadata/test.rs` cover lenient parsing and agent alert excerpts.

## Prior art

None found.
