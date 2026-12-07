---
pr: 9907
title: "fix(notifications): show nameless mentions as their kind in alert text"
date: 2026-11-05
area: "notifications"
crates:
  - "email_formatting"
  - "mention_utils"
  - "model_notifications"
paths:
  - "crates/email_formatting/src/test.rs"
  - "crates/mention_utils/AGENTS.md"
  - "crates/mention_utils/src/parse.rs"
  - "crates/mention_utils/src/tests.rs"
  - "crates/model_notifications/src/metadata/test.rs"
severity: user-facing
source: enriched
---

# fix(notifications): show nameless mentions as their kind in alert text

[#9907](https://github.com/macro-inc/macro/pull/9907), merged 2026-11-05.

## Symptom

Push alerts and digests could omit nameless mentions or display their markup.

## Root cause

`PlainTextFormatter` printed the empty name, and the parser did not accept payloads that omitted it.

## Fix

`crates/mention_utils/src/parse.rs` defaults absent cached names and formats unnamed mentions using their block kind in angle brackets. Real names still take precedence.

## How it was found

_not recorded_

## Prevention

`mention_utils/src/tests.rs` and `model_notifications/src/metadata/test.rs` cover nameless mention text. `email_formatting/src/test.rs` checks escaping in digests.

## Prior art

- [#9379](https://github.com/macro-inc/macro/pull/9379): Switched agent session alerts from mention markup to plain-text names.
