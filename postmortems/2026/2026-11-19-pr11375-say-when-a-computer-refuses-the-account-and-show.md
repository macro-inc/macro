---
pr: 11375
title: "fix(computers): say when a computer refuses the account, and show Retry trying"
date: 2026-11-19
area: "computers"
crates:
  - "agent_harness_service"
  - "web"
paths:
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/features/settings/computers/browser-test/buy-flow.browser.e2e.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/claude.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/fixture-state.ts"
  - "apps/web/src/features/settings/computers/core/claude-sign-in-failure.test.ts"
  - "apps/web/src/features/settings/computers/core/claude-sign-in-failure.ts"
  - "apps/web/src/features/settings/computers/core/computer-display.test.ts"
  - "apps/web/src/features/settings/computers/core/computer-display.ts"
  - "apps/web/src/features/settings/computers/views/claude-sign-in-dialog.tsx"
  - "apps/web/src/features/settings/computers/views/claude-sign-in-flow.tsx"
  - "apps/web/src/features/settings/computers/views/computer-setup-dialog.tsx"
  - "apps/web/src/features/settings/views/team-agent-claude.tsx"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/computer-claude.test.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/computer-claude.ts"
  - "docs/agent-guide/settings.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/computers/claude.rs"
  - "services/agent_harness_service/src/computers/claude/test.rs"
severity: user-facing
source: backfilled
---

# fix(computers): say when a computer refuses the account, and show Retry trying

[#11375](https://github.com/macro-inc/macro/pull/11375), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

When a computer's runtime refused the account with 403 (the account wasn't in the computers rollout yet), guided setup on Macro credits stopped on "Couldn't finish setting up" with no reason. Retry did send the Claude sign-out again, but it failed at once and the screen came back unchanged, so it looked like Retry did nothing. That second request is the repeated `claude-sign-out` in the traces. Connect Claude said only "Couldn't get a sign-in link from the computer."

## Fix

- The harness puts `code: rollout_disabled` on its rollout 403; a caller without manage rights still gets a bare 403. The Claude client maps the code to `ROLLOUT_DISABLED` on sign-in and sign-out, and a bare 403 stays `FORBIDDEN`.
- `ROLLOUT_DISABLED` reads "Computers aren't available for this account yet." in guided setup's finish step, in the Claude sign-in alert, and in the switch-to-credits failure toasts. Before a link exists the sign-in offers Try again; after a code was pasted the sign-in still waits, so the same code can be pasted again.
- `FORBIDDEN` reads "You can't change this computer. Ask a team owner or admin." with no Retry in guided setup and no action in the sign-in alert, since retrying can't grant the right.
- Retry shows **Retrying…** and is disabled while its attempt runs, then shows the reason again or finishes setup.
- The computers browser fixture can make Claude sign-out answer either 403. The computers and team-agents suites cover both refusals on both surfaces.
- Unrelated test fix: the team-agents Members fixture now answers `POST /channels/get_or_create_dm`, which Message <name> calls since an earlier change; without it "the inviter hears when the agent is ready" fails on main and would block this PR's CI.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts`
- `apps/web/src/features/settings/computers/browser-test/buy-flow.browser.e2e.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/claude.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/fixture-state.ts`
- `apps/web/src/features/settings/computers/core/claude-sign-in-failure.test.ts`
- `apps/web/src/features/settings/computers/core/computer-display.test.ts`
- `apps/web/src/lib/service-clients/service-agent-harness/computer-claude.test.ts`

## Prior art

_not recorded_
