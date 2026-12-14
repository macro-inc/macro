---
pr: 284
title: "fix(agents): keep team agents off machines their team doesn't share"
date: 2026-12-09
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/core/agent-team-runtime.test.ts"
  - "apps/web/src/features/settings/core/agent-team-runtime.ts"
  - "apps/web/src/lib/i18n/locales/en/settings-agents.ts"
  - "postmortems/2026/2026-12-09-pr284-keep-team-agents-off-unshared-machines.md"
severity: user-facing
source: written
---

# fix(agents): keep team agents off machines their team doesn't share

[#284](https://github.com/macro-inc/macro-internal/pull/284).

## Symptom

In the create-agent screen, changing the agent's options and pressing Create showed only "Failed to create agent". Closing and reopening the screen, then creating again, worked.

## Root cause

The editor offered "Team" under Who can use it for every runtime. The bots service refuses a team agent on a macrod machine that has no team grant (`ensure_harness_usable` → `harness_granted_to_team` false → `BotError::Unauthorized`, HTTP 401), and the editor mapped every failure to the generic toast. Reopening the screen reset the share choice to Private, so the retry passed the check.

## Fix

`runtimeServesTeam` (`core/agent-team-runtime.ts`) mirrors the server rule from the machine's `shared_team_ids`. The editor disables Team with the reason when the selected machine isn't shared with the team, refuses to submit that pairing, and switches the agent to Private when a person picks such a machine while Team is selected.

## How it was found

Production traces for the reported attempts: four web spans for POST /dss/agents answering 401 from one tab (two per click, the auth retry; traces 814fb51c8ea9ed50000fd7e14efb6f9d, 495c2753a6896ce54c82a2034ac1df8f, 970e7ceed2d2a8f4d0b8c7b0559560e8, 9fc5efd430d9c10d406b46450fc8dcef; their server spans weren't retained), then a 201 from a reloaded tab (trace 66fb7e10cfb78746e57ba15d10b20b8d) for a private agent on the person's paired machine. The read replica showed that machine has no team grant, the person is a member of their team, and the created agent is private. Of the create path's 401 checks, only the team grant fits.

## Prevention

Unit test for `runtimeServesTeam`; editor tests in `Agents.test.tsx` for the unshared fallback (Private checked, Team disabled, created without a team) and the team-shared machine (created as a team agent).

## Prior art

- [#10160](https://github.com/macro-inc/macro/pull/10160): added sharing runtimes with teams, the grant this check reads; the editor never learned the rule.
- [#10671](https://github.com/macro-inc/macro/pull/10671) `postmortems/2026/2026-11-13-pr10671-pre-select-the-new-agent-in-try-it-and-end-setup.md`: another editor-runtime selection bug in `Agents.tsx`; keep the editor's runtime choice consistent with server state.
- [#10597](https://github.com/macro-inc/macro/pull/10597) `postmortems/2026/2026-11-13-pr10597-deliver-composer-session-requests-to-team-shared.md`: team scoping of shared runtimes must hold on every path, not only one.
