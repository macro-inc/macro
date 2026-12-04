---
pr: 8046
title: "fix(web): increase PR mention pill max-width from 20em to 32em"
date: 2026-10-14
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
severity: user-facing
source: backfilled
---

# fix(web): increase PR mention pill max-width from 20em to 32em

[#8046](https://github.com/macro-inc/macro/pull/8046), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The PR mention pill was truncating titles too aggressively, showing ellipsis early even when there was plenty of horizontal space available in channel messages.

This change increases the max-width from `20em` (~320px) to `32em` (~512px), allowing approximately 60% more characters to be visible before truncation.

## How it was found

_not recorded_

## Prevention

- Unit tests updated to reflect the new width values
- All tests pass
- Visual demonstration created showing before/after comparison

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-b779a7d2-5e92-4100-b029-33bef1b816ea?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-b779a7d2-5e92-4100-b029-33bef1b816ea&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
