---
pr: 5989
title: "fix(agent-session): rename the split title by double-click, drop the pencil"
date: 2026-09-01
area: "agent-session"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/lib/core/component/InlineTitleEditor.tsx"
severity: user-facing
source: enriched
---

# fix(agent-session): rename the split title by double-click, drop the pencil

[#5989](https://github.com/macro-inc/macro/pull/5989), merged 2026-09-01.

## Symptom

A single click on the agent session tab could place a caret in its title, and hovering showed a pencil.

## Root cause

The split label mounted a live title input even when the user was not renaming.

## Fix

Render static text by default in `SplitLabel.tsx` and mount `InlineTitleEditor` on double-click or a touch tap. Use autofocus and exit handling for commit on blur or Enter and cancel on Escape.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
