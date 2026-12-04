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
source: enriched
---

# fix(forms): show inaccessible poll cards and share agent-posted polls with the channel

[#9325](https://github.com/macro-inc/macro/pull/9325), merged 2026-11-02.

## Symptom

Channel members could see an empty agent-created poll card while its owner saw the poll.

## Root cause

The card omitted inaccessible and missing states. Channel sharing missed top-level responses, and form creation through code mode recorded the user without the bot attribution used by sharing.

## Fix

Render explicit unavailable states in `DocumentCard.tsx`. Find the initiating request for top-level delivery and preserve bot attribution when the form route creates a form.

## How it was found

Production traces showed repeated 403 responses for a member until the form was shared.

## Prevention

Add card, message delivery, creation lookup, and form attribution tests in `DocumentCard.test.tsx`, `channels/src/domain/message_delivery/test.rs`, `pg_agent_creations/test.rs`, and `forms/src/inbound/axum_router/test.rs`.

## Prior art

- [#9134](https://github.com/macro-inc/macro/pull/9134): Introduced agent channel delivery sharing.
