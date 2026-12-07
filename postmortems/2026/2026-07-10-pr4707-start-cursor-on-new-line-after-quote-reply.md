---
pr: 4707
title: "fix(channel): start cursor on new line after quote reply"
date: 2026-07-10
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Input/ChannelInput.tsx"
  - "js/app/packages/channel/Input/tests/select-trailing-paragraph.ts"
  - "js/app/packages/channel/Input/types.ts"
  - "js/app/packages/channel/Input/utils/select-trailing-paragraph.ts"
  - "js/app/packages/channel/StandaloneThread/EditableThread.tsx"
severity: user-facing
source: enriched
---

# fix(channel): start cursor on new line after quote reply

[#4707](https://github.com/macro-inc/macro/pull/4707), merged 2026-07-10.

## Symptom

Quote-replying in a channel thread left the caret inside the quote, so typing extended the quoted text.

## Root cause

The Markdown importer stripped the whitespace-only paragraph after the quote and could restore selection at the start of imported content.

## Fix

`ChannelInput.restoreSnapshot` supports `cursor: 'trailing-paragraph'` and invokes `$selectTrailingParagraph` after restoring content. The channel and standalone thread quote handlers request it so typing begins below the quote.

## How it was found

_not recorded_

## Prevention

`channel/Input/tests/select-trailing-paragraph.ts` verifies that a trailing quote gets a paragraph and an existing final paragraph is reused.

## Prior art

- [#4316](https://github.com/macro-inc/macro/pull/4316): Adjusted when thread reply inputs acquire focus.
