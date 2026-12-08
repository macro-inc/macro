---
pr: 9412
title: "fix(email): allow selecting the subject's final word"
date: 2026-11-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/components/email-thread-title.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): allow selecting the subject's final word

[#9412](https://github.com/macro-inc/macro/pull/9412), merged 2026-11-03.

## Symptom

Selecting an email subject skipped its final word, including the only word of a one-word subject.

## Root cause

The final-word wrapper inherited disabled selection.

## Fix

Apply `select-text` to the wrapper in `email-thread-title.tsx`. Keep its existing no-wrap behavior.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
