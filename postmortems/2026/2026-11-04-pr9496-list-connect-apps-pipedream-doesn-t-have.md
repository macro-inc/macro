---
pr: 9496
title: "fix(pipedream_mcp): list Connect apps Pipedream doesn't have"
date: 2026-11-04
area: "pipedream_mcp"
crates:
  - "pipedream_mcp"
  - "src"
paths:
  - "crates/pipedream_mcp/AGENTS.md"
  - "crates/pipedream_mcp/src/outbound/connect.rs"
  - "crates/pipedream_mcp/src/outbound/connect/test.rs"
severity: user-facing
source: backfilled
---

# fix(pipedream_mcp): list Connect apps Pipedream doesn't have

[#9496](https://github.com/macro-inc/macro/pull/9496), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Connect's catalog has 40 live apps, and a flagged user on Macro dev sees 39. The adapter addresses apps by the Pipedream slugs they replace and drops any app with none, so Mercury can't be seen or connected.

Pipedream has no Mercury app, so a real slug doesn't exist. An app with no Pipedream slugs now goes by its Connect id in `search`, `retrieve`, and `app_for_slug`. Apps with slugs behave as before: `airtable` still doesn't resolve for Airtable, whose slug is `airtable_oauth`.

Only users with the `macro-connect` flag are affected. Meta Ads will need this too once it goes live.

Tested: `cargo test -p pipedream_mcp outbound::connect` (7 pass, with Mercury added to the catalog fixture). Not run against dev.

CodeRabbit's two open threads describe cases that don't exist today, so there's no code for them. Mercury is the only app with no Pipedream slug, and Pipedream has no Mercury app to give it one later. No Connect id equals another app's slug. Both cases start with a change to Connect's registry, so that's where to handle them if they ever come up.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
