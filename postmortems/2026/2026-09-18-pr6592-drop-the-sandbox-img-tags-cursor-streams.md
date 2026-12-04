---
pr: 6592
title: "fix(cursor): drop the sandbox <img> tags Cursor streams"
date: 2026-09-18
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/domain/inline_image.rs"
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/journal/test.rs"
  - "crates/cursor_cloud_agents/src/domain/mod.rs"
severity: user-facing
source: backfilled
---

# fix(cursor): drop the sandbox <img> tags Cursor streams

[#6592](https://github.com/macro-inc/macro/pull/6592), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Cursor agents stream `` in their prose when they take a screenshot: Cursor's own `walkthrough-artifacts` skill says to "include HTML-tag references to the artifacts inline", and our MCP instructions say to refer to files "by file name only". The file lives in Cursor's sandbox, so the transcript renders the tag as literal `` text — and then shows the real image anyway, because the artifact pull re-hosts it and appends `` at the end of the turn.

This drops that tag as it streams. `InlineImageFilter` (new, `domain/inline_image.rs`) holds text from a `<` while it could still become ``; a tag whose `src` has no scheme is dropped, a hosted one is kept, and prose is released unchanged. Held text is flushed on `result`, a terminal `status`, and `step-started`, so an unclosed tag can never swallow the answer.

It lives in `ReplayMachine`, so live capture and `session/load` replay project the same way, no journal frame changes, and it cannot error (no new poison path). `RunState.text` — the answer of record used for the restatement check — stays the raw stream.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
