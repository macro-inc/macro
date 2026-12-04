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
source: backfilled
---

# fix(notifications): show nameless mentions as their kind in alert text

[#9907](https://github.com/macro-inc/macro/pull/9907), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Mobile push alerts showed Macro mentions badly. #9379 stopped agent-session alerts from showing raw `<m-document-mention>{…}` markup, but agents write document mentions with an empty `documentName` (or none at all), because the app fills in the live name. The plain-text formatter printed that empty name, so an agent reply like "I made <doc> from <database>." arrived as `I made  from .`. A tag with no `documentName` failed to parse and still showed raw markup. Bot messages posted in channels have the same problem, and so do email digests, which build their text the same way.

MACRO-4852: https://macro.com/app/task/01a1ada3-d9ad-795e-900f-382e39764d6e

## Fix

`PlainTextFormatter` writes a nameless document mention as its kind in angle brackets, taken from `blockName`. A real `documentName` still wins.

```
"I made <m-document-mention>{…"documentName":"","blockName":"md"…}</m-document-mention>
 from <m-document-mention>{…"documentName":"","blockName":"database"…}</m-document-mention>."
  before: "I made  from ."
  after:  "I made <document> from <database>."
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/mention_utils/src/tests.rs`

## Prior art

_not recorded_
