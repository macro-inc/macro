# account_manager_core

The domain: models, ports and services. No I/O. Family guide: [`account_manager`](../AGENTS.md).

## Map

- `models`: Domain models for account managers.
- `ports`: Ports (trait contracts) for the account manager domain.
- `service`: Account manager service implementation.

## Gotchas

- Access expires 30 days from approval and after 7 days unused; only the
  managed person renews it, from a personal session. Expiry is read-time
  (`AccountManagerGrant::at`, and `macro_authorization`'s `find_owner`
  query), never a stored status: windows live in `models.rs`, and `find_owner`
  repeats them as SQL intervals, so change both. Renewal revives lapsed access.
- Requests are limited per requester and per target by counting rows
  (`request_load`); re-asking a pending pair is never limited.
- A team admin's switch (`team.account_managers_enabled`) refuses asking,
  approving and accepting for members (403 `TEAM_DISABLED`), revokes their
  grants, and `find_owner` stops resolving them; only the managed side's
  team counts.
