# email_refresh_handler

Hourly Lambda that re-subscribes a slice of Gmail inboxes to push, queues grant
health probes, and schedules deletion of unused, inactive and ownerless links.
It only enqueues `LinkManagerMessage`s, all as `LinkManagerSender::Sweep`, so
they go to `email_service`'s maintenance queue (`LinkMaintenanceQueue`) and
never delay a person's removal.

## Checks

- `just rust-nextest -p email_refresh_handler --all-features -j 8`

## Gotchas

- Preserve the independent clock reads and concurrent refresh and health work.
- Unused and inactive deletion runs every hour in production only, at most
  `STALE_LINKS_PER_RUN` of each, skipping links whose removal started within a
  day. Never queue a day's worth at once: each removal purges a mailbox, and
  the old 05:00 UTC batch held MacroDB past its provisioned IOPS for hours.
- Deletion reads both groups first, then sends unused before inactive IDs.
- Query and send failures are logged and swallowed; the Lambda returns success.
- Keep signed casts, SQL hash expressions, id order and strict age cutoffs
  unchanged.
- The ownerless sweep runs every hour in every environment, at most 100 links
  per run, and logs `ownerless_links`. Account deletion's own `DeleteUser` is
  not retried (FusionAuth never redelivers `user.delete.complete`) and only
  finds links whose credentials the deleted account held. Its predicate relies
  on every live link's owner being a "User" row; a promoted shared mailbox's
  row is deleted only after its link. Keep it that way for any new owner kind.
