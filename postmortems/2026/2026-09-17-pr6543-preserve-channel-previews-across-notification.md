---
pr: 6543
title: "fix(web): preserve channel previews across notification cache updates"
date: 2026-09-17
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.test.tsx"
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(web): preserve channel previews across notification cache updates

[#6543](https://github.com/macro-inc/macro/pull/6543), merged 2026-09-17.

## Symptom

A notification or other GraphQL cache refresh could navigate a channel preview and disrupt its scroll or composer focus.

## Root cause

`PreviewPanelContent` treated a replacement entity object as a new selection even when its channel target was unchanged.

## Fix

`PreviewPanel.tsx` keys channel navigation on stable message, thread, and target identity. The preview context still receives current metadata.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/PreviewPanel.test.tsx` covers keeping the preview mounted through entity updates.

## Prior art

- [#6428](https://github.com/macro-inc/macro/pull/6428): addressed reply target routing and preview behavior for the same channel surfaces.
