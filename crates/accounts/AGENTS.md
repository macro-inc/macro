# crates/accounts

## What it is

Accounts and teams: team membership and seats, onboarding, user API keys and languages, invites, account managers, system status, the native app service, last-online tracking, the password vault and its import, and the Microsoft OAuth grant and mobile welcome email stores.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`account_manager`](account_manager/AGENTS.md) | Part of account security: lets an agent account (`User."isAgent"`) manage a person's account. |
| [`account_manager/core`](account_manager/core/AGENTS.md) (package `account_manager_core`) | Part of `account_manager`: the domain: models, ports and services. No I/O. |
| [`account_manager/inbound`](account_manager/inbound/AGENTS.md) (package `account_manager_inbound`) | Part of `account_manager`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`account_manager/outbound`](account_manager/outbound/AGENTS.md) (package `account_manager_outbound`) | Part of `account_manager`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`gtm_invite`](gtm_invite/AGENTS.md) | Belongs to growth/GTM tooling: personal, time-limited signup links Macro staff create for prospects. |
| [`gtm_invite/core`](gtm_invite/core/AGENTS.md) (package `gtm_invite_core`) | Part of `gtm_invite`: the domain: models, ports and services. No I/O. |
| [`gtm_invite/inbound`](gtm_invite/inbound/AGENTS.md) (package `gtm_invite_inbound`) | Part of `gtm_invite`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`gtm_invite/outbound`](gtm_invite/outbound/AGENTS.md) (package `gtm_invite_outbound`) | Part of `gtm_invite`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`last_online_tracker`](last_online_tracker/AGENTS.md) | Belongs to notifications/presence: tracks each user's last-seen timestamp in Redis, written off the hot path through a background worker, for presence and notification … |
| [`last_online_tracker/core`](last_online_tracker/core/AGENTS.md) (package `last_online_tracker_core`) | Part of `last_online_tracker`: the domain: models, ports and services. No I/O. |
| [`last_online_tracker/inbound`](last_online_tracker/inbound/AGENTS.md) (package `last_online_tracker_inbound`) | Part of `last_online_tracker`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`last_online_tracker/outbound`](last_online_tracker/outbound/AGENTS.md) (package `last_online_tracker_outbound`) | Part of `last_online_tracker`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`microsoft_oauth_grant_db_utils`](microsoft_oauth_grant_db_utils/AGENTS.md) | Compatibility helpers for encrypted Microsoft OAuth envelopes in the legacy `microsoft_oauth_grants` table, keyed by owner and normalized email address. |
| `mobile_welcome_email_db_client` |  |
| [`native_app_service`](native_app_service/AGENTS.md) | Part of the native apps (Tauri desktop and iOS). |
| [`native_app_service/core`](native_app_service/core/AGENTS.md) (package `native_app_service_core`) | Part of `native_app_service`: the domain: models, ports and services. No I/O. |
| [`native_app_service/inbound`](native_app_service/inbound/AGENTS.md) (package `native_app_service_inbound`) | Part of `native_app_service`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`native_app_service/outbound`](native_app_service/outbound/AGENTS.md) (package `native_app_service_outbound`) | Part of `native_app_service`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`onboarding`](onboarding/AGENTS.md) | Part of the onboarding feature (`/setup`). |
| [`onboarding/core`](onboarding/core/AGENTS.md) (package `onboarding_core`) | Part of `onboarding`: the domain: models, ports and services. No I/O. |
| [`onboarding/inbound`](onboarding/inbound/AGENTS.md) (package `onboarding_inbound`) | Part of `onboarding`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`onboarding/outbound`](onboarding/outbound/AGENTS.md) (package `onboarding_outbound`) | Part of `onboarding`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`password_events`](password_events/AGENTS.md) | Kafka event models for the `macro.passwords` topic: committed vault facts addressed to one account, such as the resolution of an agent's access request. |
| [`password_realtime`](password_realtime/AGENTS.md) | Live fan-out of `macro.password_vault` hints to this process's GraphQL subscribers, keyed by vault. |
| [`password_realtime/core`](password_realtime/core/AGENTS.md) (package `password_realtime_core`) | Part of `password_realtime`: the domain: models, ports and services. No I/O. |
| [`password_realtime/inbound`](password_realtime/inbound/AGENTS.md) (package `password_realtime_inbound`) | Part of `password_realtime`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`password_import`](password_import/AGENTS.md) | Passwords import: parses 1Password and Bitwarden exports into items the team vault (`crates/accounts/passwords`) accepts. |
| [`password_import_wasm`](password_import_wasm/AGENTS.md) | The browser adapter for `password_import`: wasm-bindgen `detect` and `parse`, returning the parsed export in the vault's import batch shapes. |
| [`passwords`](passwords/AGENTS.md) | Team credential vault hosted by document_storage_service. |
| [`passwords/core`](passwords/core/AGENTS.md) (package `passwords_core`) | Part of `passwords`: the domain: models, ports and services. No I/O. |
| [`passwords/inbound`](passwords/inbound/AGENTS.md) (package `passwords_inbound`) | Part of `passwords`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`passwords/outbound`](passwords/outbound/AGENTS.md) (package `passwords_outbound`) | Part of `passwords`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`system_status`](system_status/AGENTS.md) | Platform status banner: Macro staff set the status (operational, degraded, major outage with a message) and every user sees a banner while it is not operational. |
| [`system_status/core`](system_status/core/AGENTS.md) (package `system_status_core`) | Part of `system_status`: the domain: models, ports and services. No I/O. |
| [`system_status/inbound`](system_status/inbound/AGENTS.md) (package `system_status_inbound`) | Part of `system_status`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`system_status/outbound`](system_status/outbound/AGENTS.md) (package `system_status_outbound`) | Part of `system_status`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`teams`](teams/AGENTS.md) | Part of account/workspace management — team membership, invites, roles, CRM/analytics settings, and the `macro.teams` lifecycle event producer that other features … |
| [`teams/core`](teams/core/AGENTS.md) (package `teams_core`) | Part of `teams`: the domain: models, ports and services. No I/O. |
| [`teams/inbound`](teams/inbound/AGENTS.md) (package `teams_inbound`) | Part of `teams`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`teams/outbound`](teams/outbound/AGENTS.md) (package `teams_outbound`) | Part of `teams`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`user_api_key`](user_api_key/AGENTS.md) | Part of account security — creates, lists, and deletes a user's API keys. |
| [`user_api_key/core`](user_api_key/core/AGENTS.md) (package `user_api_key_core`) | Part of `user_api_key`: the domain: models, ports and services. No I/O. |
| [`user_api_key/inbound`](user_api_key/inbound/AGENTS.md) (package `user_api_key_inbound`) | Part of `user_api_key`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`user_api_key/outbound`](user_api_key/outbound/AGENTS.md) (package `user_api_key_outbound`) | Part of `user_api_key`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`user_language`](user_language/AGENTS.md) | Part of the interface language setting. |
| [`user_language/core`](user_language/core/AGENTS.md) (package `user_language_core`) | Part of `user_language`: the domain: models, ports and services. No I/O. |
| [`user_language/inbound`](user_language/inbound/AGENTS.md) (package `user_language_inbound`) | Part of `user_language`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`user_language/outbound`](user_language/outbound/AGENTS.md) (package `user_language_outbound`) | Part of `user_language`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/accounts/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
