---
pr: 7170
title: "fix(channels): make mobile Invite button a tappable glass island"
date: 2026-09-29
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/channel-invite-button.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): make mobile Invite button a tappable glass island

[#7170](https://github.com/macro-inc/macro/pull/7170), merged 2026-09-29.

## Symptom

Reported in channel: the new person-plus button in the mobile channel header was not clickable. It landed in #7005 (`ChannelInviteButton`), which portals it into `SplitHeaderRight` without a `HeaderIsland`. On touch devices the whole split header is `touch:pointer-events-none` and only islands re-enable pointer events (and draw the floating glass pill), so the button painted bare next to the Call pill but never received a tap.

## Root cause

_not recorded_

## Fix

- `NewChannelBlockAdapter`: wrap the invite button in its own `HeaderIsland` (`px-1`, same as the Call island). That both makes it tappable and gives it the glass look. `empty:hidden` drops the pill when the button is not offered (DMs, non-participants).
- `channel-invite-button`: use the `ghost` variant inside the touch island so it matches the Call pill (desktop keeps `outline` + "Invite" label).
- `docs/AGENT_GUIDE/channels.md`: note the mobile glass pill / `HeaderIsland` requirement.

No feature flag — an earlier commit briefly added `enable-channel-invites` after misreading "should likely be glass" as "should likely be in dev"; that was reverted.

## How it was found

_not recorded_

## Prevention

Cursor Cloud stack + `team-perms` seed, Playwright with iPhone 14 emulation (`pointer: coarse`, touch), logged in as alice, `acme-hq` team channel. Playwright `tap()` refuses to hit an element that does not receive pointer events, so it doubles as the regression probe.

Before (matches the reported screenshot): `insideIsland=false pointerEvents=none`, `elementFromPoint` returns the header div, tap times out.

[Before: bare invite icon next to Call pill](https://cursor.com/agents/bc-a950dd75-76b4-4e8b-8b2c-0b0aa184fe22/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-invite-before.png)

After (ungated, glass island): `insideIsland=true pointerEvents=auto`, hit target is the button, tap opens the dialog.

[After: invite in its own glass island](https://cursor.com/agents/bc-a950dd75-76b4-4e8b-8b2c-0b0aa184fe22/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-invite-after.png)
[Invite dialog opened by tap on mobile](https://cursor.com/agents/bc-a950dd75-76b4-4e8b-8b2c-0b0aa184fe22/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-invite-dialog-after-tap.png)

DM channel on mobile: no invite button and the island stays `display: none` (no empty pill). Desktop: button still `outline` with "Invite" label; click opens the dialog.

Checks: `just check` OK, invite modal/primitive vitest suites pass.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-a950dd75-76b4-4e8b-8b2c-0b0aa184fe22?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a950dd75-76b4-4e8b-8b2c-0b0aa184fe22&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
