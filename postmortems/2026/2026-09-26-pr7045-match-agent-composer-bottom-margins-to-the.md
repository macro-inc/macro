---
pr: 7045
title: "fix: match agent composer bottom margins to the channel input"
date: 2026-09-26
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/agents-view.css"
  - "apps/web/src/features/block-agent/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix: match agent composer bottom margins to the channel input

[#7045](https://github.com/macro-inc/macro/pull/7045), merged 2026-09-26.

## Symptom

On desktop, the agent composers sat farther above the pane edge than the channel composer.

## Root cause

The standalone agent block used 18 px of bottom padding, and the Agents pane dock used 16 px. The channel composer used 10 px.

## Fix

`Block.tsx` and `agents-view.css` set their desktop bottom padding to 10 px to match the channel composer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
