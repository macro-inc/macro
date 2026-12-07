# connector

The connector service, as a hexagonal family. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md) (the grant migration job).

## Gotchas

- No credential for a user's app ever leaves the service: no inbound port
  returns a token, key or password. Callers ask the service to make the call.
- Every inbound call acts for a `MacroUserId`. Over HTTP it comes only from a
  verified connector token (`connector_token`, via `MacroTokens`), never
  from a path or body.
- The core never branches on provider or auth mode; every provider difference
  is one of the parts in `core/src/provider.rs`.
- The interfaces in `core/src` (`ports`, `provider`, `model`, `provider_def`) change only through the family's
  maintainer; adapters and pipelines code against them.

## Checks

- `cargo test -p connector_core`

## Interface changes

Every change to the frozen interfaces since the project owner approved them, with why:
[INTERFACE_CHANGES.md](INTERFACE_CHANGES.md). Only the project manager
approves one; add its entry there in the same change.
