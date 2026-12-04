---
pr: 11251
title: "fix(projects): offer Cmd+K Copy link and Copy ID on a project page"
date: 2026-11-18
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/project-detail.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(projects): offer Cmd+K Copy link and Copy ID on a project page

[#11251](https://github.com/macro-inc/macro/pull/11251), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A project page registered no entity commands, so Cmd+K listed no Copy link or Copy ID for the open project; they were only in its title menu. The project detail now registers them with `useBlockEntityCommands` on the split panel's hotkey scope while its Overview shows, as task and document pages do, so they are there as soon as the page opens; the Tasks section is left out because its task list registers the same command tokens for its rows there, and in Home the panel's scope is the preview's own (`PreviewFrame`), so Home's list keeps its keys. Copy link writes the same URL as the title menu's Copy Link, and the generic set also brings the tag and notification commands Home's project rows already offer.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
