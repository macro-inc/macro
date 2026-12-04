---
pr: 7090
title: "fix(web): keep the mobile compose send button filled in the header island"
date: 2026-09-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/index.css"
severity: user-facing
source: backfilled
---

# fix(web): keep the mobile compose send button filled in the header island

[#7090](https://github.com/macro-inc/macro/pull/7090), merged 2026-09-28.

## Symptom

On mobile, the send button in the standalone email composer's header pill was effectively invisible: a dark arrow on the dark island with no filled circle.

## Root cause

#6944 added the `header-actions` utility, which flattens every `[data-button]` under the split header's right slot to `border-0 bg-transparent rounded-xl` (quiet, hover-only desktop actions). On touch, the compose toolbar portals through `SplitHeaderRight` into that same slot, wrapped in a `HeaderIsland`. The `.header-actions [data-button]` selector out-specifies `SendButton`'s `bg-ink`, so the fill was dropped and the arrow rendered in `text-surface-4` against the chrome island. The bottom "Ask AI" composer, which uses the same `SendButton` outside the header, was unaffected.

## Fix

Stop the flattening at an island boundary: `& [data-button]:not([data-header-island] *)`. Touch header islands own their controls' chrome. The other `header-actions` consumers (channel and agents top bars) contain no islands and are unchanged.

## How it was found

_not recorded_

## Prevention

Reproduced in Chrome with iPhone emulation against the local stack (the `/email/links` response stubbed with one inbox so the composer is enabled). Before the fix the send button computed `background-color: transparent`, `border-radius: 12px`; after it computes `bg-ink` with a full radius, in both dark and light themes.

[Before and after](https://cursor.com/agents/bc-9ac07a53-a6eb-4043-b98f-4524a1c4d142/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-email-send-button-before-after.png)

[Mobile compose after fix (dark)](https://cursor.com/agents/bc-9ac07a53-a6eb-4043-b98f-4524a1c4d142/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-email-compose-after-dark.png)

`just check` passes.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-9ac07a53-a6eb-4043-b98f-4524a1c4d142?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9ac07a53-a6eb-4043-b98f-4524a1c4d142&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
