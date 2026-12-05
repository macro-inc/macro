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
source: enriched
---

# fix(flags): turn agent DMs on in dev and default new flags on in dev

[#8162](https://github.com/macro-inc/macro/pull/8162), merged 2026-10-18.

## Symptom

The development app omitted agents from the message picker and hid Message on agent profiles and settings.

## Root cause

The environment-only `ENABLE_AGENT_DMS` flag defaulted to false and the development build did not set its override.

## Fix

Default the agent DM flag to `DEV_MODE_ENV` in `featureFlags.ts`. Document the development default for agent discovery and for new feature flags.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7456](https://github.com/macro-inc/macro/pull/7456): Introduced agent DMs and the affected discovery controls.
