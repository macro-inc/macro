---
pr: 1136
title: "fix(logging): log lexical responses"
date: 2026-01-22
area: "logging"
crates: []
paths:
  - "rust/cloud-storage/lexical_client/src/parse_markdown.rs"
severity: user-facing
source: enriched
---

# fix(logging): log lexical responses

[#1136](https://github.com/macro-inc/macro/pull/1136), merged 2026-01-22.

## Symptom

Empty Markdown responses from the Lexical service produced no warning in the client.

## Root cause

`lexical_client/src/parse_markdown.rs` decoded successful responses without checking whether `CognitionResponseData.data` was empty.

## Fix

Inspect the decoded value in both parsing paths and warn when the Markdown is empty. Keep returning the decoded response to the caller.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
