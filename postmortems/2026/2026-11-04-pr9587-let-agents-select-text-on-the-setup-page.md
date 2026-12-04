---
pr: 9587
title: "fix(web): let agents select text on the setup page"
date: 2026-11-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-setup/agent-setup-page.tsx"
severity: user-facing
source: backfilled
---

# fix(web): let agents select text on the setup page

[#9587](https://github.com/macro-inc/macro/pull/9587), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

The app turns off text selection by default, so the SDK token and the rest of the agent setup page could not be selected.

## Fix

Renders each markdown block of `/app/agent-setup` in a selectable `<p>`, and removes the `<main>` and `<pre>` wrappers.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
