---
pr: 3036
title: "fix(chat): don't autofocus chat input when in preview"
date: 2026-05-04
area: "chat"
crates: []
paths:
  - "js/app/packages/block-chat/component/Chat.tsx"
severity: user-facing
source: backfilled
---

# fix(chat): don't autofocus chat input when in preview

[#3036](https://github.com/macro-inc/macro/pull/3036), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Chat block in preview was autofocusing its input on mount, stealing focus from the search bar mid-typing. The PreviewPanel then redirected focus back via DOM `.focus()`, which collapsed the contenteditable selection and dropped the cursor to position 0. Same fix as #2420 did for channels: gate `autoFocusOnMount` on `useMaybePreviewPanel()`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
