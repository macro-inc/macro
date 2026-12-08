---
pr: 3897
title: "fix(search): go to target message on result click, reusing mention navigation"
date: 2026-06-09
area: "search"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/core/component/AI/component/tool/Search.tsx"
severity: user-facing
source: enriched
---

# fix(search): go to target message on result click, reusing mention navigation

[#3897](https://github.com/macro-inc/macro/pull/3897), merged 2026-06-09.

## Symptom

Clicking a channel-message result in the AI search tool could fail to scroll to or highlight the message. A target outside the initial page could lose its highlight while loading.

## Root cause

Search results did not use the channel target-navigation API. Message selection was automatically cleared while a target outside the loaded page was absent from the index.

## Fix

Search-tool results now open and target the message through `goToLocationFromParams`. `Channel.tsx` reasserts selection once the pending target enters the loaded message index.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2100](https://github.com/macro-inc/macro/pull/2100): Addressed target navigation and highlighting in the new channel implementation.
