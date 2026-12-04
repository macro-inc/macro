---
pr: 4414
title: "fix(ai): loading state for uploaded attachments"
date: 2026-06-30
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
  - "js/app/packages/core/component/AI/util/attachment.ts"
severity: user-facing
source: backfilled
---

# fix(ai): loading state for uploaded attachments

[#4414](https://github.com/macro-inc/macro/pull/4414), merged 2026-06-30.

## Symptom

When uploading a file into an AI chat (via drag-and-drop or the attach menu), document files showed **no pending/loading state** while uploading.

The chat input's `UploadingAttachment` only handled images. Non-image documents (pdf/docx/etc.) fell through to a second `<Match when={isDssImage(...)}>` branch that is a strict subset of the `isImageAttachment` branch above it — so it was dead code and nothing rendered while a document uploaded.

## Root cause

_not recorded_

## Fix

- Replace the dead `isDssImage` branch with a `!isImageAttachment` document chip that renders a spinner + filename, mirroring the loading-state pattern already used in the channels input.
- Remove the now-unused `isDssImage` helper.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
