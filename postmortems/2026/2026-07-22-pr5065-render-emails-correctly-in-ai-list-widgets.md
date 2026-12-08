---
pr: 5065
title: "fix(dynamic-ui): render emails correctly in AI list widgets"
date: 2026-07-22
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
severity: user-facing
source: enriched
---

# fix(dynamic-ui): render emails correctly in AI list widgets

[#5065](https://github.com/macro-inc/macro/pull/5065), merged 2026-07-22.

## Symptom

Emails referenced by an AI list widget could disappear from the list. Rows also lacked
click-to-open behavior.

## Root cause

`ID_FIELD_BY_TYPE` only mapped `email_thread` to the thread ID field, even though tool
results supplied the type `email`.

## Fix

`apps/web/src/features/dynamic-ui/widgets/List.tsx` maps both types to `threadId`. It
calls `openEntityInSplitFromUnifiedList` on row clicks so the normal entity opener
handles email and other types.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
