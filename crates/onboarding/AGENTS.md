# onboarding

The `/setup` flow: one row per user for whether they are still in it, and the
state it reads (usable connections, a suggested team domain). Connecting an
app during onboarding never starts an import; that is `crates/import`.

## Gotchas

- Account deletion must delete the `user_onboarding` row explicitly
  (`authentication_service` does); it is not cascaded.
