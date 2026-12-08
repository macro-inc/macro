---
pr: 13221
title: "fix(universal-input): keep request words out of document search queries"
date: 2026-12-02
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/search_document_examples.txt"
  - "crates/universal_input/src/outbound.rs"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(universal-input): keep request words out of document search queries

[#13221](https://github.com/macro-inc/macro/pull/13221), merged 2026-12-02.

## Symptom

A generated document search could include request phrasing as literal search words and return nothing.

## Root cause

The fallback model followed the author extraction but kept request words that the author-echo guard did not remove. In-prompt examples did not reliably prevent it.

## Fix

Send worked document searches as prior user and assistant turns on the fallback path. Load them from `prompts/search_document_examples.txt` and keep the existing echo guard.

## How it was found

Repeated fallback tuning runs exposed the retained request words.

## Prevention

Add or update fallback document coverage in `crates/universal_input/src/outbound/test.rs`.

## Prior art

- [#12760](https://github.com/macro-inc/macro/pull/12760): introduced extraction of the author in described document searches.
