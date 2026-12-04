---
pr: 6485
title: "fix(mentions): an agent's hover card offers no direct message"
date: 2026-09-16
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/UserTooltip.test.tsx"
  - "apps/web/src/lib/core/component/UserTooltip.tsx"
severity: user-facing
source: backfilled
---

# fix(mentions): an agent's hover card offers no direct message

[#6485](https://github.com/macro-inc/macro/pull/6485), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hovering `@Cursor`, `@macro(new)`, `@Codex` (or any bot) in a message showed a **DM** button.

Agents are mentioned like people — their ids are `bot|<uuid>` and there is no bot-specific mention decorator, so `UserMention` renders them through the same `UserTooltip` a person gets. `canTreatAsUser()` only excludes missing/deleted ids and connected secondary inboxes, so a bot passed it and got the DM action.

Clicking it creates a DM channel the agent never reads. An agent answers where it was mentioned; a silent DM thread looks like a conversation being ignored.

Other surfaces already handle this — `UserIcon` short-circuits `isBotPrincipalId` to a plain avatar with no tooltip, and `BotIcon`'s doc comment says it "carries no DM-on-click or user tooltip behavior". The mention hover card was the one path that missed it.

## How it was found

_not recorded_

## Prevention

- `bun run vitest run src/lib/core/component/UserTooltip.test.tsx` — 8 pass, including two new cases: a person still gets the DM action, an agent does not (and keeps the rest of the card).
- `bun run type-check`, `biome check` on the changed files.
- Not exercised in a browser — happy to run the app against dev and hover a `@cursor` mention if you want that before merge.

## Prior art

_not recorded_
