# reminders

Email only: private email snoozes (durable inbox restoration, scheduled
dispatch, notifications) and email follow-up reminders. The web Reminders view
and task reminders are not here.

## Checks

- `cargo test -p reminders --all-features`: the Postgres tests sit behind the
  `postgres` feature, and the Outlook follow-up tests run the real `email`
  service over Postgres.
