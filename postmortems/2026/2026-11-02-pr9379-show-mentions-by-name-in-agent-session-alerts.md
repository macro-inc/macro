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
source: backfilled
---

# fix(notifications): show mentions by name in agent session alerts

[#9379](https://github.com/macro-inc/macro/pull/9379), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Push alerts for agent sessions ("<bot> finished", "<bot> needs an answer") showed the agent's prose with raw mention markup, such as `<m-user-mention>{"userId":…}</m-user-mention>` and `<m-document-mention>{…}</m-document-mention>`, instead of names. Channel alerts already replace mention tags with the names they show. MACRO-4563

## Fix

- `model_notifications`: `agent_excerpt` runs agent prose through `PlainTextFormatter`, the formatter channel alerts use, before flattening and truncating it. A settled alert whose prose is only hidden tags falls back to the session name, as empty prose does.
- `mention_utils`: adds `ParsedXmlText::parse_lenient`. Agent replies are Markdown, where a stray `<` (`Vec<String>`, `a < b`) is ordinary text, and the strict parser rejects the whole input on one. The lenient parse keeps a `<` that does not open an `<m-*>` tag as text and still unwraps the tags around it. From the first `<m-*>` tag that does not parse, the rest stays as written, as alerts showed it before. Retrying after each one rescanned the rest of the input, which made a long reply full of unclosed tags take seconds. The strict `parse` is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/mention_utils/src/tests.rs`

## Prior art

_not recorded_
