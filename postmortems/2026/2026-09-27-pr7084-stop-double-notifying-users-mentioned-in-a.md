---
pr: 7084
title: "fix(agent_harness): stop double-notifying users mentioned in a channel prompt"
date: 2026-09-27
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_session"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/sessionMentionedMetadata.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/sessionMentionedMetadataOriginMessageId.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_harness/src/domain/notifications.rs"
  - "crates/agent_harness/src/domain/notifications/test.rs"
  - "crates/agent_harness/src/domain/service/lifecycle_events.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/events.rs"
  - "crates/agent_session/src/domain/events/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(agent_harness): stop double-notifying users mentioned in a channel prompt

[#7084](https://github.com/macro-inc/macro/pull/7084), merged 2026-09-27.

## Symptom

When a channel message mentions a user *and* dispatches a coding agent (e.g. `@alice @Cursor look at this`), the mentioned user received two notifications for one message:

1. `channel_mention`, sent by the channels service when the message is posted.
2. `agent_session_mentioned`, sent by the agent harness when it accepts that same message text as the session's prompt (`enqueue_then_dispatch` → `publish_mentions`).

The same happens for channel-thread follow-ups that mention a user, since every posted prompt re-runs mention publishing.

## Root cause

_not recorded_

## Fix

- `SessionMentionedMetadata` (the `agent_session.mentioned` lifecycle fact) now carries `origin_message_id`: the channel or document message the prompt was posted as, taken from the prompt's `AnnounceOrigin`. It is `None` for prompts typed into the session view.
- `plan_mentioned` in `agent_harness::domain::notifications` plans nothing when `origin_message_id` is set — the message service already notified those users on the post itself. This mirrors the existing `settled` / `waiting_for_input` exception for chat agents' announced turns.
- Mentioned users are still shared into the session; only the duplicate notification goes away. Session-view prompts keep their `agent_session_mentioned` notification since nothing else speaks for them.
- Regenerated the storage OpenAPI spec and the web + SDK clients for the new optional field.

## How it was found

_not recorded_

## Prevention

- `agent_harness` notifications: new `a_mention_in_a_posted_message_is_already_announced` (both coding and chat bots).
- `agent_harness` service: `a_prompt_naming_others_publishes_mentioned_without_its_author` now asserts the origin message id and that no mention notification is sent; new `a_prompt_from_the_session_view_notifies_the_people_it_names` covers the session-view path still notifying.
- `cargo test -p agent_harness -p agent_session`: 319 + 294 passed.
- `cargo clippy -p agent_harness -p agent_session` with `-Dwarnings`: clean.
- `apps/web` `bun run check` and `packages/sdk` `bun run check` + hydrate tests: pass.
- `just check`: rustfmt, biome and ast-grep pass; the recipe's oxlint step exits 1 with "No files found to lint" because the only changed TS files are generated (ignored) — a pre-existing tooling quirk, not a finding.


<div><a href="https://cursor.com/agents/bc-4c40023a-1aa7-43cc-8dd9-709060a243e5?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-4c40023a-1aa7-43cc-8dd9-709060a243e5&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
