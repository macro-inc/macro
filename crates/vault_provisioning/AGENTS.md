# vault_provisioning

## What it is

Passwords: creates a team's OpenBao vault (its `team-{uuid}` namespace and
everything in it) on its first save, through a scoped provisioner identity.
Create-only: it never replaces or deletes. The service binary is
`services/openbao_provisioner`.

## How it works

`TeamVaultProvisioner` is a port of `TeamSetup.run` in
`infra/openbao/openbao_provisioning.py` with `overwrite=False`: audit guard,
lifecycle role first (so any namespace can be purged), namespace create gated by
the caller's deadline, then mounts, KV config, `macro` auth, JWT config, policy
and role. Each piece is read, created if missing, kept if it matches, and
refused as `Incompatible` if it differs. The trusted document storage service
keys come from the root `auth/macro-lifecycle/config`, which `bootstrap_root`
writes.

## Start here

- `src/domain/service.rs`: the state machine and its retry/race rules.
- `src/domain/spec.rs`: embeds `infra/openbao/team_vault_spec.json`.
- `src/inbound/axum_router.rs`: `PUT`/`GET /internal/teams/{team_id}/vault`,
  internal key only; status mapping (409 incompatible, 503 unavailable).
- `src/outbound/openbao.rs`: provisioner login (KMS-signed JWT, per request)
  and the `openbao_client` calls.

## Scope

- Owns: create-only team vault provisioning and readiness.
- Not here: `bootstrap_root`, overwrite/reconcile and the provisioner policy
  (Python operator tools in `infra/openbao`); vault reads/writes of secrets
  (`crates/passwords`); the HTTP wire protocol (`crates/openbao_client`).

## Checks

- `cargo test -p vault_provisioning`
- Real provider (a disposable OpenBao 2.7.2 with the redacting audit device,
  see `infra/openbao/README.md` "Provisioner fixture tests"):
  `PASSWORDS_TEST_OPENBAO_ADDRESS=http://127.0.0.1:<port> BAO_TOKEN=root cargo test -p vault_provisioning -- --ignored`.
  The root token only arranges state, through `fixture_root.py`.

## Gotchas

- The team vault spec is shared with Python and with the provisioner policy
  that pins every written value. Change `team_vault_spec.json` only together
  with a `bootstrap_root` run that re-renders that policy; a mismatch shows up
  as `Unavailable(Forbidden)` and an `error!` naming the piece.
- The deadline gates only the namespace create; later steps may run past it
  because they are create-only and resumable.
- Never record tokens, JWTs, PEMs, policy text, or provider messages on spans.

## Related

- Rules: `.agents/rules/observability.md` · Docs: `docs/design/passwords.md`
