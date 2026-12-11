# onboarding

The `/setup` flow: one row per user for whether they are still in it, and the
state it reads (usable connections, a suggested team domain). Connecting an
app during onboarding never starts an import; that is `crates/importers/import`.
It also stores the per-address claims behind the "continue on desktop" email a
mobile lead gets before signing up (`mobile_welcome_email`, used by
`authentication_service`). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Account deletion must delete the `user_onboarding` row explicitly
  (`authentication_service` does); it is not cascaded.
