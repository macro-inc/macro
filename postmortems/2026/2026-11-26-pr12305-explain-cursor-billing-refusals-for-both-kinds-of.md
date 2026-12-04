---
pr: 12305
title: "fix(agents): explain Cursor billing refusals for both kinds of plan"
date: 2026-11-26
area: "agents"
crates:
  - "cursor_cloud_agents"
  - "docs"
  - "web"
paths:
  - "apps/docs/AI/cursor.mdx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/test.rs"
  - "crates/cursor_cloud_agents/src/domain/error.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/inbound/acp/test.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
severity: user-facing
source: backfilled
---

# fix(agents): explain Cursor billing refusals for both kinds of plan

[#12305](https://github.com/macro-inc/macro/pull/12305), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Cursor refuses to start a cloud-agent run with the error code
`usage_limit_exceeded` for two reasons, and only its message tells them
apart:

- prepaid credit used up: "Your prepaid balance is used up. Add funds or
  enable auto top-up in your billing settings to keep going." (The X
  Subscription plans)
- too close to a spend limit: "You need to increase your hard limit.
  Background Agent requires at least $2 remaining until your hard limit."
  (legacy Cursor plans)

Macro's notice for that code was written for the second wording only. A
person whose prepaid credit ran out saw "Cursor usage limit reached ... no
background-agent budget left ... Raise the spending limit in your Cursor
dashboard", with a link to a dashboard settings tab that their plan doesn't
use. It read like a disabled feature rather than a billing problem they can
fix.

## Fix

- `cursor_cloud_agents::domain::error::UsageLimitExceeded::notice` now says
  "Cursor billing stopped this message: Your Cursor account is out of prepaid
  credit, or too close to its spend limit to start a run. Add credit or raise
  the limit in Cursor's billing settings, then send the message again." It is
  true of both refusals, so it still matches on the code alone, never on
  Cursor's wording.
- The notice links to a new section of the Cursor docs page
  (`HELP_URL`, `macro.com/docs/AI/cursor#cursor-usage-and-billing`) instead
  of a Cursor dashboard URL. Where credit and limits live depends on the
  plan (grok.com for The X Subscription, cursor.com for legacy plans), and
  the docs can follow Cursor's changes without a deploy.
- `apps/docs/AI/cursor.mdx`: the requirements note says each session is
  billed to the Cursor account, and a new "Cursor usage and billing" section
  says what to change on each kind of plan.
- The API test now covers both bodies Cursor sends. The service and ACP
  tests, the test fake and the notice sample in the agent debug gallery are
  updated to the new wording.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
