---
pr: 13880
title: "fix(web): start the teammate sidebar's admin-only reads only for admins"
date: 2026-12-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/teammate-sidebar/AGENTS.md"
  - "apps/web/src/features/teammate-sidebar/views/panes/computer-pane.tsx"
  - "apps/web/src/features/teammate-sidebar/views/panes/pane-states.tsx"
  - "apps/web/src/features/teammate-sidebar/views/shared/teammate-sidebar-body.tsx"
  - "apps/web/src/features/teammate-sidebar/views/teammate-sidebar.tsx"
severity: user-facing
source: written
---

# fix(web): start the teammate sidebar's admin-only reads only for admins

[#13880](https://github.com/macro-inc/macro/pull/13880), merged 2026-12-04.

## Symptom

A team member who is not an owner or admin, opening an agent teammate's Mail
or Costs pane, saw a loading state and then "Admins only"; the Computer pane
also requested the browser network list. Each was a request the server was
always going to refuse.

## Root cause

The panes mounted their reads unconditionally and learned the role only from
the server's `null` (mail) or `FORBIDDEN` (costs) answer, although the client
already knew it through `useIsTeamAdmin`. The DM's prefetch called
`isTeamAdmin()` without the agent's team id.

## Fix

`AdminsOnly` wraps Mail and Costs: loading while the team query loads, admins
only for anyone else without mounting the pane, the pane itself for the
agent's team owners and admins (or when the role can't be read, so the server
decides). The network read and the prefetch check `isTeamAdmin(agent.teamId)`,
the same rule as the server's `AdminTeamRole`.

## How it was found

Code reading during a cleanup audit of the web app.

## Prevention

None added: no unit test covers pane mounting without module mocking, which
the web test rules ban in `.test.tsx`. The gate lives in one component that
new admin-only panes reuse.

## Prior art

- [#3983](https://github.com/macro-inc/macro/pull/3983): `useIsTeamAdmin` is false until the team loads; gating on it alone flashes "Admins only" to admins, so `AdminsOnly` waits on the team query first.
- [#4886](https://github.com/macro-inc/macro/pull/4886): a client admin gate stricter than the server hid actions from members; here the gate was checked against the server's `AdminTeamRole` on all three reads.
