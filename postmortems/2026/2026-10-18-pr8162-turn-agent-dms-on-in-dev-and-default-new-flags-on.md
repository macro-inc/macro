---
pr: 8162
title: "fix(flags): turn agent DMs on in dev and default new flags on in dev"
date: 2026-10-18
area: "flags"
crates:
  - "web"
paths:
  - ".agents/skills/feature-flags/SKILL.md"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(flags): turn agent DMs on in dev and default new flags on in dev

[#8162](https://github.com/macro-inc/macro/pull/8162), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Agent DMs (#7456) merged, but nobody on dev.macro.com could see them. `ENABLE_AGENT_DMS` was an env-only flag that defaulted to `false`, and dev builds never set `VITE_ENABLE_AGENT_DMS`. So Create → Message offered no agents, and neither a bot's profile nor Settings → Agents had a **Message** button. Locally the author's `VITE_ENABLE_AGENT_DMS=true` hid the problem.

**The fix**

- `ENABLE_AGENT_DMS` now defaults to `DEV_MODE_ENV`, as other env-only flags that are on in dev do. Production stays off.
- The channels agent guide now says the flag is on in development builds.

**Guidance for new flags**

Most flags are on in dev by default. Agent DMs got `false` from the feature-flag skill's example for env-only flags.

- The skill's example now uses `DEV_MODE_ENV`.
- The skill now says a new flag is usually on in dev: `DEV_MODE_ENV` for an env-only flag, `onInDev` for a remote one. A flag kept off in dev says why in a comment.
- The skill also notes that the PostHog-or-env-only question decides where a flag lives, not who sees it.
- `defineFlag`'s doc comment says the same, instead of suggesting you leave the default out to get `false`.

**Not in this PR**

`HIDE_AGENT_DM_SESSIONS` on `agent-harness-service` is still off in dev. Until it is on, each DM's backing session also appears in the Agents and Home session lists. Turning it on is a Doppler setting plus a redeploy; see `docs/agent-guide/channels.md`.

**Validation**

- `just check` passes and the web type-check is clean.
- Web tests for the flag registry, agent DMs, channels, the channel composer and agent settings: 112 pass in 13 files.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
