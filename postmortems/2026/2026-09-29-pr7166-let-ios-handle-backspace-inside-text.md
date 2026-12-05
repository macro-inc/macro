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
source: enriched
---

# fix(web): let iOS handle Backspace inside text

[#7166](https://github.com/macro-inc/macro/pull/7166), merged 2026-09-29.

## Symptom

On iPhone, holding Backspace deleted one character at a time, and Backspace after glide typing deleted a letter instead of the word.

## Root cause

Lexical rich text prevented the keydown default and deleted one character itself, stopping iOS from generating its native deletion.

## Fix

`nativeIosBackspacePlugin.ts` lets iOS handle Backspace at a collapsed caret inside text through `beforeinput`. `pluginManager.ts` registers it while leaving boundary and higher-priority handlers available.

## How it was found

_not recorded_

## Prevention

`nativeIosBackspacePlugin.test.ts` covers native handling inside text and preservation of default editor handling at the start of a block.

## Prior art

- [#7052](https://github.com/macro-inc/macro/pull/7052): The editor work from which this Backspace change was split.
