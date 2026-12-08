# crates/accounts

Accounts and teams: team membership and seats, onboarding, user API keys and languages, invites, account managers, system status, the native app service, last-online tracking, and the Microsoft OAuth grant and mobile welcome email stores.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`account_manager`](account_manager/AGENTS.md), [`gtm_invite`](gtm_invite/), [`last_online_tracker`](last_online_tracker/AGENTS.md), [`microsoft_oauth_grant_db_utils`](microsoft_oauth_grant_db_utils/AGENTS.md), [`mobile_welcome_email_db_client`](mobile_welcome_email_db_client/AGENTS.md), [`native_app_service`](native_app_service/), [`onboarding`](onboarding/AGENTS.md), [`system_status`](system_status/AGENTS.md), [`teams`](teams/AGENTS.md), [`user_api_key`](user_api_key/AGENTS.md), [`user_language`](user_language/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
