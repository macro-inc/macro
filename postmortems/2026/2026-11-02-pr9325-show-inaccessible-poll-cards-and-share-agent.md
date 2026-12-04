---
pr: 9325
title: "fix(forms): show inaccessible poll cards and share agent-posted polls with the channel"
date: 2026-11-02
area: "forms"
crates:
  - "channels"
  - "forms"
  - "web"
paths:
  - ".sqlx/query-887a7fa028bd086a426d53040995846cb162a53df4a6053cf105869e3d15f0e6.json"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/message_delivery.rs"
  - "crates/channels/src/domain/message_delivery/test.rs"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/outbound/pg_agent_creations.rs"
  - "crates/channels/src/outbound/pg_agent_creations/test.rs"
  - "crates/forms/AGENTS.md"
  - "crates/forms/Cargo.toml"
  - "crates/forms/src/inbound/axum_router/forms.rs"
  - "crates/forms/src/inbound/axum_router/test.rs"
  - "crates/forms/src/inbound/axum_router/test/fakes.rs"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/forms.md"
severity: user-facing
source: backfilled
---

# fix(forms): show inaccessible poll cards and share agent-posted polls with the channel

[#9325](https://github.com/macro-inc/macro/pull/9325), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

A channel member opened a poll an agent posted and saw an empty card: the card
frame and header, no question, no options. The poll's owner saw it fine.

Root cause, from production traces:

- The member had no access to the poll's form: every form fetch they made
  returned 403 until the agent was explicitly asked to share it with the
  channel.
- The card only rendered a loading state and an accessible state. For
  `no_access` (and `does_not_exist`) it rendered nothing inside a card that
  still reserved the poll's height: an empty frame.
- Channel delivery (#9134) should have shared the form, but skipped it twice:
  - The agent posted the poll card as a new top-level message. The share step
    looks for the person's request in the bot message's own thread, found
    none, and shared nothing.
  - The agent created the form through code mode, which calls `POST /forms`
    with an SDK token for the requester. That handler ignored the token's
    agent attribution, so the form's `created` activity named the user, not
    the agent's bot, and never matched "created by this bot for this person".

Macro tasks:
- MACRO-4512

## Fix

- **Card** (`DocumentCard.tsx`): a document card whose item is inaccessible
  says "You don’t have access to this poll" (or form/item); a deleted one
  says "This poll was deleted". It shows a plain status, not a
  request-access control, because access requests don't support forms.
- **Channels** (`message_delivery.rs`, `PgAgentCreations`): a bot message
  that starts its own thread, with no request from the person in it, falls
  back to the person's latest message in the channel
  (`channel_request_sent_at`). A reply never falls back, and only items the
  same bot created on the person's behalf since the request are shared. The
  span records which request bound applied.
- **Forms** (`POST /forms`): records the SDK token's `agent_id` as the acting
  bot, as the native form tool does, and records it on the span. Access
  checks (the table receipt) still run as the plain user.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx`

## Prior art

_not recorded_
