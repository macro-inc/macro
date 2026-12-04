---
pr: 10242
title: "fix(mcp): load the Macro MCP server in Claude Code sessions"
date: 2026-11-12
area: "mcp"
crates: []
paths:
  - ".mcp.json"
severity: user-facing
source: enriched
---

# fix(mcp): load the Macro MCP server in Claude Code sessions

[#10242](https://github.com/macro-inc/macro/pull/10242), merged 2026-11-12.

## Symptom

The repository's MCP server did not load in coding-agent sessions.

## Root cause

The server entry in `.mcp.json` had a URL but omitted its transport type, so the client skipped it.

## Fix

The entry declares `type` as `http`. The client now lists it as a configured server awaiting sign-in.

## How it was found

The client listing command reported the URL entry was skipped for missing a type.

## Prevention

No new regression test added.

## Prior art

None found.
