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
source: enriched
---

# fix(home): list a chat started from Home as soon as it opens

[#9646](https://github.com/macro-inc/macro/pull/9646), merged 2026-11-12.

## Symptom

A conversation started from desktop Home opened immediately but could take minutes to appear in the list, and it was not highlighted there.

## Root cause

The agent lifecycle recorded no activity when a person started a session, so Home waited for the first reply notification.

## Fix

`lifecycle_activity.rs` maps a person-started session's opened event to Created activity. The harness publishes after commit and before sandbox startup. `HomeList.tsx` highlights the started session when its row arrives without taking keyboard focus from the conversation.

## How it was found

_not recorded_

## Prevention

`crates/agent_session/src/domain/lifecycle_activity/test.rs` and `apps/web/src/features/home/home-agent-composer.test.tsx` cover activity mapping and Home composer behavior.

## Prior art

None found.
