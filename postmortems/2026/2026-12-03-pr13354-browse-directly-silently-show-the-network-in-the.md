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
source: backfilled
---

# fix(macro-box): browse directly silently, show the network in the Computer pane

[#13354](https://github.com/macro-inc/macro/pull/13354), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

When a teammate's browser fell back to its computer's own address (no residential proxy free, Macro unreachable, or a failed proxy), it opened a local "Browsing directly" page as its first tab. The agent read that page as an instruction to wait for a proxy, and stopped browsing. Proxy state must never show in the agent's browser: an empty or failing pool means browsing directly, silently.

An empty or exhausted pool is expected, yet every round on every replica logged it as an error.

## Fix

- The direct browser opens no page of its own and starts the way Chrome normally does. The `browsingDirectlyPages` derivation and the launcher's pages argument are gone. The guest journal and Macro's `direct` events still record why.
- The teammate panel's Computer pane shows a Network row: "Residential (US)", or "Direct" with the reason. It is built from the browser network events and visible to team owners and admins.
- The pool's state (`PoolState::of`: healthy, running low, exhausted, line not served) is logged once per replica when it changes, instead of every round:
  - exhausted and running low are warnings;
  - only "line not served", which is a defect, stays an error;
  - the round span records `pool_state`, `free` and `waiting_asking`.
  The exhausted monitor now reads the warning.
- The VM test checks that a direct browser opens no `file://` or "Browsing directly" tab. Its helper now waits for the current browser to have started direct before checking it.

The macro-box VM test is rerunning on the final commit. The previous run failed only in the test's own timing, which the last commit fixes. The result follows in a comment.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/teammate-sidebar/core/browser-network.test.ts`
- `nix/macro-box/_vm-test.nix`

## Prior art

_not recorded_
