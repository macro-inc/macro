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
source: backfilled
---

# fix(email): allow selecting the subject's final word

[#9412](https://github.com/macro-inc/macro/pull/9412), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Selecting an email subject omits its final word because the inline wrapper uses the app's default disabled text selection.

## Fix

- Enable text selection on the final-word wrapper, including single-word subjects.
- Document full-subject selection in the email agent guide.

| Before | After |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
