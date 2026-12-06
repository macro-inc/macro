---
pr: 69
title: "fix: prevent email from double-sending"
date: 2025-11-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Block.tsx"
  - "js/app/packages/block-email/component/ComposeEmailInput.tsx"
  - "js/app/packages/block-email/signal/email.ts"
  - "js/app/packages/block-email/util/markThreadAsSeen.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
severity: user-facing
source: enriched
---

# fix: prevent email from double-sending

[#69](https://github.com/macro-inc/macro/pull/69), merged 2025-11-11.

## Symptom

Triggering send a second time while the first email was pending could send two copies.

## Root cause

The asynchronous send handler in `js/app/packages/block-email/component/BaseInput.tsx` did not track whether a send was already in progress.

## Fix

Add an `isPendingSend` signal and set it before preparing the message in `BaseInput.tsx`. The send handler returns early while a send or upload is pending or the message body is blank.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
