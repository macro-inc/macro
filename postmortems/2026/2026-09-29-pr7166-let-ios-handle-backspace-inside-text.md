---
pr: 7166
title: "fix(web): let iOS handle Backspace inside text"
date: 2026-09-29
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/native-ios-backspace/nativeIosBackspacePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/native-ios-backspace/nativeIosBackspacePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/pluginManager.ts"
severity: user-facing
source: backfilled
---

# fix(web): let iOS handle Backspace inside text

[#7166](https://github.com/macro-inc/macro/pull/7166), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On iPhone, holding Backspace deleted one character at a time and never sped up to whole words. A single Backspace right after glide typing removed one letter instead of the whole word.

`@lexical/rich-text`'s Backspace handler calls `preventDefault()` on the keydown and deletes one character itself. On iOS that cancels the keyboard's own deletion. The keyboard sends its deletions as `beforeinput` events (a word-sized target range, or `deleteWordBackward`), which Lexical already applies. Lexical makes the same exception for Korean iOS keyboards (facebook/lexical#5841).

`nativeIosBackspacePlugin` lets the keydown through on iOS when the caret is collapsed inside text at offset > 0. Lexical still does the deletion from `beforeinput`. At the start of a block, with a node selection, or when mention or media handlers claim the key (they run at a higher priority), Lexical keeps handling Backspace as before.

Split out of #7052.

## How it was found

On a physical iPhone, in any document or the composer:
- Type two or three sentences and hold Backspace. Before: steady one-character deletes. After: within a second or two it moves to deleting whole words.
- Glide-type a word, then press Backspace once. Before: one letter goes. After: the whole word goes.
- Check nothing else changed: Backspace at the start of a list item turns it into a paragraph, a selected mention chip deletes as a whole, and Backspace at the start of a paragraph joins it to the previous one.

## Prevention

`bunx vitest run` on the new plugin test: a Backspace inside text is not cancelled on iOS, and a Backspace at the start of a block still is. The first test fails with the plugin removed. `just check` passes. Not yet tried on a physical iPhone.

## Prior art

_not recorded_
