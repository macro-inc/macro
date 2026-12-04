---
pr: 7980
title: "fix(ai): withhold Anthropic fast mode until the account is approved"
date: 2026-10-13
area: "ai"
crates:
  - "agent"
  - "agent_inmem"
  - "web"
paths:
  - "apps/web/src/components/ui/components/SpeedToggle.docs.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/SpeedToggle.test.tsx"
  - "apps/web/src/lib/core/component/AI/constant/speed.ts"
  - "crates/agent/src/model/metering/per_call.rs"
  - "crates/agent/src/model/speed.rs"
  - "crates/agent/src/model/speed/test.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_inmem/src/domain/model_options/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(ai): withhold Anthropic fast mode until the account is approved

[#7980](https://github.com/macro-inc/macro/pull/7980), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Anthropic has not approved this account for Claude fast mode yet, so the product was offering a speed that the provider will reject.

- Composers no longer show the lightning control for Opus 5.5, and they send standard speed even when the saved preference is on.
- Session config and the agent loop reject `fast` for Anthropic models. OpenAI ultrafast is unchanged.
- Delivered `:fast` usage can still be priced, so billing stays correct if a provider reports that tier.
- Flip `ANTHROPIC_FAST_MODE_ENABLED` in `crates/agent/src/model/speed.rs` and restore the Opus branch in `acceleratedSpeed` once the application is approved.

## How it was found

_not recorded_

## Prevention

- [x] `cargo test -p agent --lib speed`
- [x] `cargo test -p agent --lib fast_claude`
- [x] `cargo test -p agent_inmem --lib changing_speed`
- [x] `cargo test -p agent_inmem --lib speed_is_advertised`
- [x] `bun run test src/lib/core/component/AI/component/input/SpeedToggle.test.tsx`
- [x] `just check`
- [x] UI gallery: Opus 5.5 has no bolt; GPT-6 Astra / GPT-6.1 Sol still toggle Ultrafast (6×)



<div><a href="https://cursor.com/agents/bc-cab2c511-e651-40a2-9699-27b87983dfd0?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-cab2c511-e651-40a2-9699-27b87983dfd0&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
