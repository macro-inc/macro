---
pr: 13354
title: "fix(macro-box): browse directly silently, show the network in the Computer pane"
date: 2026-12-03
area: "macro-box"
crates:
  - "team_agents"
  - "web"
paths:
  - "apps/web/src/features/teammate-sidebar/core/browser-network.test.ts"
  - "apps/web/src/features/teammate-sidebar/core/browser-network.ts"
  - "apps/web/src/features/teammate-sidebar/views/panes/computer-pane.tsx"
  - "apps/web/src/lib/i18n/locales/en/teammate-sidebar.ts"
  - "apps/web/src/lib/queries/team-agents/keys.ts"
  - "apps/web/src/lib/queries/team-agents/oversight.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.ts"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/browser_proxies.rs"
  - "crates/team_agents/src/domain/browser_proxies/test.rs"
  - "infra/stacks/monitoring/monitors/agent-browser-proxies.ts"
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/_agent.nix"
  - "nix/macro-box/_vm-test.nix"
  - "nix/macro-box/files/agent-browser"
severity: user-facing
source: enriched
---

# fix(macro-box): browse directly silently, show the network in the Computer pane

[#13354](https://github.com/macro-inc/macro/pull/13354), merged 2026-12-03.

## Symptom

A teammate could stop browsing when the direct-network fallback opened a status page. An
exhausted proxy pool also logged repeated errors.

## Root cause

The launcher inserted a local status page into the browser, where the agent interpreted
it as an instruction, and the pool logged exhaustion on every round.

## Fix

`nix/macro-box/files/agent-browser` and `_agent.nix` launch the direct browser without
the status page. The teammate Computer pane shows the current network from oversight
events, and `crates/team_agents/src/domain/browser_proxies.rs` logs pool state changes.

## How it was found

_not recorded_

## Prevention

`nix/macro-box/_vm-test.nix` checks that direct browsing opens without the status tab.
`apps/web/src/features/teammate-sidebar/core/browser-network.test.ts` and
`crates/team_agents/src/domain/browser_proxies/test.rs` cover network display and pool
state.

## Prior art

None found.
