---
pr: 8047
title: "fix(pr-mention): render as plain link when GitHub is not connected"
date: 2026-10-14
area: "pr-mention"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
severity: user-facing
source: enriched
---

# fix(pr-mention): render as plain link when GitHub is not connected

[#8047](https://github.com/macro-inc/macro/pull/8047), merged 2026-10-14.

## Symptom

A pull request mention could display an interactive but unsynced pill when GitHub was disconnected.

## Root cause

The mention renderer used the rich PR UI without considering link status, and keyboard activation could still select an internal PR by ID.

## Fix

Check `useGithubLinkStatusQuery` in `PullRequestMention.tsx`. Render a plain external link when unlinked or reauthentication is required, and have Enter use the same external destination.

## How it was found

_not recorded_

## Prevention

Cover connection states, an existing internal ID and Enter in `PullRequestMention.test.tsx`.

## Prior art

None found.
