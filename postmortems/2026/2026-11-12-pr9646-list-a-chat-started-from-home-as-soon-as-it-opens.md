---
pr: 9646
title: "fix(home): list a chat started from Home as soon as it opens"
date: 2026-11-12
area: "home"
crates:
  - "agent_session"
  - "document_storage_service"
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-agent-composer.test.tsx"
  - "apps/web/src/features/home/home-agent-composer.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/lifecycle_activity.rs"
  - "crates/agent_session/src/domain/lifecycle_activity/test.rs"
  - "crates/agent_session/src/domain/mod.rs"
  - "docs/agent-guide/home.md"
  - "services/document_storage_service/src/service/activity.rs"
severity: user-facing
source: backfilled
---

# fix(home): list a chat started from Home as soon as it opens

[#9646](https://github.com/macro-inc/macro/pull/9646), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A conversation sent from the desktop Home composer opened in Home's detail pane, but its row joined Home's list only after the session's first reply notified its owner, which takes seconds to minutes when the sandbox is cold. It was also never highlighted while open. The work feed had nothing to list earlier: starting a session recorded no activity for the person who started it.

## Fix

- The agent session domain maps a person-started session's `opened` lifecycle event to their Created activity, and deleting a session purges its activity (`crates/agent_session/src/domain/lifecycle_activity.rs`). Sessions started by an agent or a routine are ignored, as before.
- DSS's activity consumer subscribes to `macro.agent_session_lifecycle`. The harness publishes `opened` once the session's row and grants commit and before the sandbox boots, so the work feed lists the row, and pushes it live to every signed-in device, while the session is still starting.
- Home highlights the composer's new session like a clicked row as soon as the list contains it, without moving keyboard focus out of the conversation.
- Creating the session stays a REST write that the server answers authoritatively, with no optimistic row: there is no GraphQL mutation for it to queue through the normalized cache.
- Agent guide (`docs/agent-guide/home.md`) and `crates/agent_session/AGENTS.md` describe the behaviour.

Phone Home has no composer (it is the notifications feed), so it is unchanged.

MACRO-4312

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/home-agent-composer.test.tsx`

## Prior art

_not recorded_
