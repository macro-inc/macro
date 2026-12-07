# teams_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`teams`](../AGENTS.md).

## Map

- `billing_seats`: Team membership for the AI billing domain, through its ports.
- `colleague_directory`: `ColleagueDirectory` adapter backed by the contacts directory.
- `contacts_enqueuer`: `ContactsEnqueuer` adapter backed by the contacts ingress.
- `crm_enqueuer`: SQS-backed adapter for the `teams_core::crm_enqueuer::CrmEnqueuer` port.
- `customer_repo`: Implementation for CustomerRepository using Stripe.
- `join_announcement_repo`: MacroDB-backed adapter for `teams_core::join_announcement::JoinAnnouncementRepository`.
- `team_analytics`: `TeamAnalytics` adapter backed by `analytics_client::AnalyticsClient`.
- `team_crm_settings_repo`: MacroDB-backed adapter for `teams_core::team_crm_settings_repo::TeamCrmSettingsRepository`.
- `team_repo`: Implementation for TeamRepository using MacroDB.
- `sdk`: The teams core bound to the `async-stripe` SDK: the types and service the production composition uses.

## Checks

Keep SQLx enum/link-share mirrors private and convert to public core types
before applying policy. Query texts and fixture bytes are public contracts.
Deletion test fixtures use the real `clear_team` registry proof and fail
before deletion if a fixture unexpectedly owns content.
