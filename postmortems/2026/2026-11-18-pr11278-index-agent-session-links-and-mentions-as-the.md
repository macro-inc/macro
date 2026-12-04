---
pr: 11278
title: "fix(search): index agent-session links and mentions as the text they show"
date: 2026-11-18
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/outbound/agent_session_search.rs"
  - "services/search_processing_service/src/outbound/agent_session_search/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): index agent-session links and mentions as the text they show

[#11278](https://github.com/macro-inc/macro/pull/11278), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Agent-session search indexed each message's text with its chip markup, so a link in a prompt landed in the index as `<m-link>{"url":…,"text":…,"title":""}</m-link>` and a mention as its JSON. Searches matched markup the transcript never shows, and search snippets displayed it.

## Fix

`outbound/agent_session_search.rs` writes the text out before indexing, the way agent notifications already do (`model_notifications::agent_excerpt`): `mention_utils`' `PlainTextFormatter` over `ParsedXmlText::parse_lenient`. Prompts and replies are prose rather than valid markup, so the lenient parse keeps `Vec<String>`, `a < b` and HTML as written.

That formatter drops tags it does not know, including `<m-paste>`, which the agent composer writes for a long paste and for a quoted reply. A paste is therefore written as its `content` first, which keeps the words the raw JSON used to index; a paste whose JSON does not parse stays as written.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
