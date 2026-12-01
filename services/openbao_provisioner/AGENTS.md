# openbao_provisioner

## What it is

Passwords: the internal service that creates a team's OpenBao vault when the
document storage service asks. It is the only holder of the provisioner
identity (its own KMS key, root `macro-provisioner` JWT mount). The logic is
in `crates/vault_provisioning`; this binary only composes it.

## Scope

- Owns: `PUT`/`GET /internal/teams/{team_id}/vault` and `GET /health`.
- Callers: the document storage service only, with `x-internal-auth-key`
  set to `OPENBAO_PROVISIONER_AUTH_KEY` (a key no other service holds).
  No gateway route, no browser caller.

## Config

`src/config.rs`, all required: `OPENBAO_PROVISIONER_KMS_KEY_ID` (key ARN;
LocalStack alias locally), `OPENBAO_PROVISIONER_JWT_ISSUER` (must match the
issuer `bootstrap_root` gave the vault's `macro-provisioner` mount), and
`OPENBAO_PROVISIONER_AUTH_KEY`. The vault address is `OpenBaoServiceUrl`.
Doppler project `openbao-provisioner` (dev, prd) does not exist yet; local
stacks get the values from `xtask_local`'s `local_env.rs`.

## Local stack

- Compose service `openbao-provisioner` (`docker/docker-compose.yml`), local
  mode only, host port `Port::OpenBaoProvisioner` (8104 on the default
  instance). In-network callers use `http://openbao-provisioner:8080`
  (`OVERRIDE_OPEN_BAO_PROVISIONER_SERVICE_URL`); it reaches the vault at
  `http://openbao:8200` (`OVERRIDE_OPEN_BAO_SERVICE_URL`).
- `localstack.rs` creates its P-256 signing key
  `alias/macro-local-openbao-provisioner-jwt` and writes the public half to
  `infra/local/generated/<instance>/openbao-provisioner-jwt.public.pem`.
  After stack up, `passwords_vault.rs` runs `infra/local/openbao/bootstrap.py`
  with that key and issuer `macro-local-openbao-provisioner`, even with no
  teams, so the service can log in.
- `OPENBAO_PROVISIONER_AUTH_KEY` is a per-instance value (`local-<instance>-openbao-provisioner`).
- Built for local stacks by `cargo x` and by `.#local-stack-binaries`
  (`localStackBinaryDefinitions` in `nix/cloud-storage.nix`), not as a deploy
  binary.

## Checks

- `cargo test -p vault_provisioning` (the logic and the routes)
- `cargo build -p openbao_provisioner`

## Gotchas

- Not deployable yet: no `.github/services-config.json` entry, stack, or
  `doppler_config` binary (its CI check needs the Doppler project). Those come
  with the infra stack. The document storage service does not call it yet, so
  local stacks still provision existing teams through `bootstrap.py`.
- The vault must have run `bootstrap_root` with this service's public key and
  issuer, or every login is refused and requests answer 503 `openbao`.
