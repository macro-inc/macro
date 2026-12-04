---
pr: 10242
title: "fix(mcp): load the Macro MCP server in Claude Code sessions"
date: 2026-11-12
area: "mcp"
crates: []
paths:
  - ".mcp.json"
severity: user-facing
source: backfilled
---

# fix(mcp): load the Macro MCP server in Claude Code sessions

[#10242](https://github.com/macro-inc/macro/pull/10242), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Claude Code skips an `.mcp.json` entry that has a `url` but no `type` (`claude mcp list` reports: *Skipped — MCP server "macro" has a "url" but no "type"*). The repo's `macro` server therefore never loaded in Claude Code sessions, which fell back to a hosted connector that has no token.

## Fix

Declare the `macro` entry as an `http` server, matching the `posthog` entry and the JSON snippet in the public MCP setup docs. With the change `claude mcp list` shows `macro` as a configured HTTP server awaiting sign-in and the config warning is gone.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
