# crates/notifications

## What it is

Notifications: the notification domain (creation, fan-out, push and email delivery), its storage, the notification inbox, and `model_notifications`, the per-kind notification payloads other domains emit.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`github_pr_notification_types`](github_pr_notification_types/AGENTS.md) | GitHub PR notification payloads and event tags. |
| [`model_notifications`](model_notifications/AGENTS.md) | Part of the notifications feature. |
| [`notification`](notification/AGENTS.md) | The notification family's entry point: re-exports `notification_core` and the optional inbound/outbound adapters. |
| [`notification/inbound`](notification/inbound/AGENTS.md) (package `notification_inbound`) | Part of `notification`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`notification/outbound`](notification/outbound/AGENTS.md) (package `notification_outbound`) | Part of `notification`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`notification/core`](notification/core/AGENTS.md) (package `notification_core`) | Part of `notification`: the domain: models, ports and services. No I/O. |
| [`notification_db_client`](notification_db_client/AGENTS.md) | Part of the notifications feature. |
| [`notification_inbox`](notification_inbox/AGENTS.md) | The unified notifications inbox: the viewer's pending notifications grouped by the entity they are filed under and cut into rows (one per channel thread, channel top … |
| [`notification_inbox/core`](notification_inbox/core/AGENTS.md) (package `notification_inbox_core`) | Part of `notification_inbox`: the domain: models, ports and services. No direct adapter I/O. |
| [`notification_inbox/outbound`](notification_inbox/outbound/AGENTS.md) (package `notification_inbox_outbound`) | Part of `notification_inbox`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/notifications/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
