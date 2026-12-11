---
pr: 943
title: "fix(crm): keep open views in place when a teammate changes who sees a record"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/persistence.ts"
  - "apps/web/src/lib/queries/crm-cache-scope.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-cache.ts"
  - "apps/web/src/lib/queries/team-agents/current-team-agents.ts"
severity: user-facing
source: written
---

# fix(crm): keep open views in place when a teammate changes who sees a record

[#943](https://github.com/macro-inc/macro-internal/pull/943).

## Symptom

When a teammate made any CRM record private, every other member's open views reloaded seconds later: an open record dropped to its skeleton and closed its open menu or sheet, CRM settings swapped for a moment to "no team" and lost the phone sheet's unsaved rules draft, a doc in another split flashed its skeleton and lost its scroll position, and a record that was just hidden went unavailable, then loading, then unavailable again.

## Root cause

A higher visibility revision for a member who could still read the CRM took the same `permission` retirement as a denial: every query but the signed-in identity and the owner's privacy controls went pending with no data, the current team included, and was read again only afterwards. Each view gated on one of those queries (record headers, the CRM settings team, the email privacy scope keyed by the team id, Drive's team agents) swapped to its fallback while they reloaded.

## Fix

A same-account, same-team change that leaves access allowed now takes a `visibility` retirement: queries nothing shows retire as before, shown queries keep their data while they are read again (their disk entries go at once and are written again only once the read answers), a refused read drops its data and keeps the refusal, and a read that does not answer (offline, past 15 s, or still running, which a later cancel would otherwise roll back to the hidden data) retires as before, also when the disk cannot be pruned. A denial upgrades an outstanding visibility retirement. A denial within the shown team also keeps that team's queries, read again in place, while a change of team still retires them, and the agents read no longer suspends on a reloading team. The retirement span records the scope and the shown and retired counts, and its `crm.access.read_again` child records kept, refused and retired. Account change and sign-out still clear everything.

## How it was found

A dev walk of the private records rollout, with a teammate's record open and other views in splits while another member made records private.

## Prevention

Persistence tests retire for a visibility change and check a shown record and the team stay on screen and are read once, a refused record shows unavailable once and loses its data and disk entry, an unshown copy is retired, a read that cannot answer or is still running is retired and a cancel cannot bring it back, and a shown copy stays off disk until it answers; the team stays through a same-team retirement and goes on a team change, including one read before its proof arrives. The access authority tests expect the visibility scope and the denial upgrade, and the record privacy spec keeps the open record and its menu through a visibility change on desktop and phone. With the retirement this replaced, the spec fails.

## Prior art

- [#923](https://github.com/macro-inc/macro-internal/pull/923): kept the signed-in identity through this retirement so routes stopped remounting; this keeps the rest of what is on screen.
- [#14001](https://github.com/macro-inc/macro/pull/14001): a lost cache transport looked like a policy change and remounted every view; fixed for that trigger only.
- [#10848](https://github.com/macro-inc/macro/pull/10848): introduced the CRM access cache and its permission retirement.
