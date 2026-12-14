# reminders

Email only: private email snoozes (durable inbox restoration, scheduled
dispatch, notifications) and email follow-up reminders. The web Reminders view
and task reminders are not here. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p reminders_core -p reminders_inbound -p reminders_outbound --all-features`: the Postgres tests sit behind the
  `postgres` feature, and the Outlook follow-up tests run the real `email`
  service over Postgres.
