---
pr: 7730
title: "fix(share): title the roster Owner when only the owner is listed"
date: 2026-10-07
area: "share"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(share): title the roster Owner when only the owner is listed

[#7730](https://github.com/macro-inc/macro/pull/7730), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The share menu's roster card was always titled "People with access to this
&lt;noun&gt;". A viewer who does not own the item cannot read its other grants, so
that card holds nothing but the owner row — the title claimed to list an
audience while showing one person.

When the roster is the owner alone (the viewer is not the owner, there are no
channel recipients, and the host contributes no direct-share rows), the card is
now titled **Owner**. The mobile share drawer's **People** tab is renamed to
**Owner** in the same case. Everything the owner sees is unchanged.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run src/lib/core/component/TopBar/ShareButton.test.tsx` in
  `apps/web` — 54 passing, including four new cases that cover the owner-only
  title and the audience title a participant still gets when recipients are
  visible (both desktop and mobile). The new cases fail against the previous
  component.
- `bunx vitest run share` in `apps/web` — 14 files, 145 tests passing.
- `just check` and `apps/web` `bun run check` (type check + biome) pass.
- Browser walkthrough on the local stack with the `team-perms` seed: Dave (edit
  access, not the owner) opening Alice's "Design Doc" share menu sees **Owner**;
  Alice, the owner, still sees **People with access to this document** with Bob
  and Dave listed.

Non-owner:

[Share dialog as a non-owner, roster titled Owner](https://cursor.com/agents/bc-5fd541a3-dee8-4639-82f8-940557139d00/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fshare_menu_non_owner_titled_owner.webp)

Owner, unchanged:

[Share dialog as the owner, roster titled People with access to this document](https://cursor.com/agents/bc-5fd541a3-dee8-4639-82f8-940557139d00/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fshare_menu_owner_titled_people_with_access.webp)

[share_menu_owner_title_owner_vs_non_owner.mp4](https://cursor.com/agents/bc-5fd541a3-dee8-4639-82f8-940557139d00/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fshare_menu_owner_title_owner_vs_non_owner.mp4)

`docs/AGENT_GUIDE/ai-chat.md`, which documents this dialog, is updated in the
same change.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-5fd541a3-dee8-4639-82f8-940557139d00?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5fd541a3-dee8-4639-82f8-940557139d00&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
