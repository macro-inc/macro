# Local Passwords vault

The local xtask Compose override starts OpenBao 2.7.2 in normal server mode. Its
HTTP API is bound to `127.0.0.1:8200` (the allocated `OpenBao` port for a named
instance), never to the browser reverse proxy. Rust
services reach `http://openbao:8200` on the instance's services network.
The server bounds requests to 90 seconds; hosted providers must enforce the same
maximum so the enrollment cleanup grace safely covers delayed setup requests.

Each Compose project has a named `<compose-project>_openbao_data` volume mounted
at `/openbao/file`. Single-node integrated Raft stores data at `/openbao/file/data`
with node ID `macro-local` and cluster address `https://127.0.0.1:8201`. On first start,
`start.sh` generates a raw 32-byte seal key from `/dev/urandom` at
`/openbao/file/seal.key`, starts the server, and initializes it once. The static
seal uses key ID `macro-local-v1` and automatically unseals on subsequent starts.
Initialization writes the root bootstrap token and recovery keys to
`/openbao/file/bootstrap.json` with mode `0600`; they never enter git or application
service environments. No manual unseal or team reseed is needed after a container
restart, stack restart, or host reboot.

The encrypted vault, its seal key, and initialization credentials share the local
volume. Anyone who can read that volume can recover its contents. Use synthetic
items only; this convenience is never suitable for hosted dev or production.
Hosted environments require an approved KMS auto-unseal, storage, backup, recovery,
TLS, provisioning identity, and durable audit design.

LocalStack provisioning creates the asymmetric P-256 KMS key
`alias/macro-local-passwords-jwt` that the document storage service signs its
ES256 JWTs with, and writes its public half to
`infra/local/generated/<instance>/passwords-jwt.public.pem`. The local service
environment gets `OPENBAO_ADDRESS`, `PASSWORDS_JWT_KMS_KEY_ID` (that alias), and
`PASSWORDS_JWT_ISSUER`; no private key leaves LocalStack. Tearing LocalStack
down replaces the key, so rerun the bootstrap below for each team afterwards.
Generated environment files are ignored by git. Applications receive no OpenBao root token.

## Retained-volume RSA-to-ES256 upgrade

Keep the existing OpenBao and Postgres volumes. Replace any retained RSA
`passwords-jwt.public.pem` with the LocalStack P-256 public key before
provisioning the vault. Run these commands at the repository root for the
running instance:

```sh
instance=macro  # Substitute the name for a named instance.
pem="infra/local/generated/$instance/passwords-jwt.public.pem"
rm -f -- "$pem"
cargo x localstack-provision --instance "$instance"
openssl pkey -pubin -in "$pem" -text -noout  # Check for prime256v1 (P-256).
just passwords_provision --instance "$instance"
```

Do this before exercising Passwords with the updated DSS. It switches existing
team mounts, lifecycle auth, and the scoped provisioner to ES256 while preserving
values, version history, and TOTP seeds. Run this explicitly after an update-only
rebuild because `just stack update` does not bootstrap the vault.

## Team vaults

Creating a team does not create its vault namespace. The document storage
service's provisioner sets it up on the team's first write, once the scoped
provisioner identity exists: `just run_local` and `just stack up` bootstrap it
with the service's Passwords public key, and provision every existing team,
during stack startup through `bring_up` (only when the stack has a team).
`just stack update` does neither. If the stack had no team at startup, create
one and run this once (it also sets up that team directly):

```sh
just passwords_provision                   # default instance
just passwords_provision --instance <name>
```

It copies the bootstrap credentials into the ignored instance directory
(`infra/local/generated/<instance>/openbao-bootstrap.json`, mode `0600`, never
printed) and runs `bootstrap.py` once with a `--team-id` per team. It is safe to
repeat: provisioning never deletes or replaces values.

To do the same by hand, copy the bootstrap credentials without printing them.
Substitute the instance's actual container name and allocated OpenBao host port
below; repeat `--team-id` for several teams:

```sh
docker cp <instance-openbao-container>:/openbao/file/bootstrap.json \
  infra/local/generated/<instance>/openbao-bootstrap.json
chmod 600 infra/local/generated/<instance>/openbao-bootstrap.json
python3 infra/local/openbao/bootstrap.py \
  --init-file infra/local/generated/<instance>/openbao-bootstrap.json \
  --address http://127.0.0.1:8200 \
  --team-id <team-uuid> \
  --jwt-public-key infra/local/generated/<instance>/passwords-jwt.public.pem \
  --jwt-alg ES256 --jwt-issuer macro-local-passwords
```

The provisioning logic lives in `infra/openbao/openbao_provisioning.py`, shared with the
hosted dev entrypoint (`infra/openbao/README.md`). The bootstrap refuses remote origins
and redirects. It may be repeated: it preserves existing values and versions,
validates mount types, and reapplies policy/auth configuration.
It does not create teams or change Postgres.

Ordinary container and stack restarts retain namespaces, mounts, auth roles,
policies, values, versions, and TOTP seeds. Use `docker compose restart` with the
instance's project and Compose files for a non-destructive restart. Set
`MACRO_ENV_FILE` to the instance's absolute `local.generated.env` path when
invoking Compose manually; `--env-file` alone does not select the services'
environment file. Compose
`down` followed by `up` also preserves named volumes when `--volumes` is omitted.
The xtask `just stack up` and `just stack down` paths can reset metadata or remove
volumes; they are not the non-destructive restart procedure. Existing stack init
snapshots do not include the vault.

Back up the entire vault volume, including its seal key and initialization
credentials. Do not delete the volume or regenerate its seal key to repair startup.

When migrating an old `server -dev` instance, preserve its in-memory values before
replacing the container, or restore only the missing synthetic values once after
initializing and provisioning the persistent vault. Postgres metadata cannot
recover secret values. Keep Postgres and every other stack volume intact.

Each `team-<uuid>` namespace contains `passwords` (KV v2, CAS required, 100 versions),
`totp`, and JWT auth at `macro`. Role `passwords-service` accepts only JWTs in the `--jwt-alg` algorithms (ES256 for the stack's LocalStack key)
from the configured issuer with `sub=macro-passwords-service`, `aud=macro-passwords`,
and a matching `team_id`. It issues 60-second tokens with only `passwords-service`
policy and no default policy. The values policy grants KV data create/read/update,
metadata read, version destroy, TOTP key create/update/delete and code read only.
It cannot list/delete metadata, soft-delete/undelete data, read TOTP key settings,
or access namespace, auth or system endpoints. This preserves the CAS deletion fence.
JWT leeway is explicitly disabled; hosted issuer and provider clocks must stay
synchronized so credential expiration and cleanup deadlines remain bounded.
The JWT `audit_id` claim maps to token audit metadata for KV/auth correlation.
Operators can correlate HMAC-protected metadata through OpenBao's audit hash API;
TOTP HTTP requests also carry the nonsecret `x-macro-audit-id` header.
Declarative root namespace audit device `passwords` emits HMAC-redacted events to stdout;
never enable `log_raw`. Standard local container log rotation bounds retention.
Bootstrap allows the non-secret `x-macro-audit-id` header in cleartext audit records
so application trace IDs can correlate provider operations without revealing values.

Run the real-provider integration check against an isolated local OpenBao. Load
the bootstrap token from the ignored credentials file without printing it:

```sh
BAO_TOKEN="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["root_token"])' \
  infra/local/generated/<instance>/openbao-bootstrap.json)" \
PASSWORDS_TEST_OPENBAO_ADDRESS=http://127.0.0.1:8200 \
PASSWORDS_TEST_OPENBAO_CONTAINER=<instance-openbao-container> \
  python3 -m unittest discover -s infra/local/openbao -p 'test_*.py'
```

The check creates synthetic team namespaces and verifies JWT login, CAS/version
history, TOTP, repeatable bootstrap, cross-team denials, and audit correlation/redaction.
Audit-log inspection requires the explicit container name. The check does not reset the
vault. It deletes only synthetic namespaces it created. Never point it at a shared or hosted environment.

Run the disposable Docker lifecycle regression independently:

```sh
PASSWORDS_TEST_OPENBAO_PERSISTENCE=1 \
  python3 -m unittest discover -s infra/local/openbao -p 'test_persistence.py'
```

It creates its own Compose project and volume, initializes and provisions a vault,
and verifies KV values/history, TOTP, auth configuration, stable credentials, and
repeatable bootstrap after container restart and container recreation. It also
runs the configured provider checks against that disposable server. Cleanup
removes only that disposable project's containers and volume.

Upstream references: [namespaces](https://openbao.org/docs/concepts/namespaces/),
[JWT API](https://openbao.org/docs/api/auth/jwt/),
[server](https://openbao.org/docs/commands/server/),
[static seal](https://openbao.org/docs/configuration/seal/static/).

The local bootstrap also provisions JWT auth at `macro-lifecycle` in the parent
namespace. Role `team-<team-id>` binds lifecycle subject/audience and that team
claim (`user_claim=team_id`). The shared templated `passwords-lifecycle` policy
limits its token to read/delete on `sys/namespaces/team-<team_id claim>`, with a
60-second maximum TTL and no default policy. `bootstrap.py` sets up these
root-level pieces with `bootstrap_root` before the teams; pass
`--provisioner-public-key`, `--provisioner-issuer` and `--provisioner-alg ES256`
(the service's Passwords public key, issuer and algorithm) to also create the scoped provisioner
identity (`infra/openbao/README.md`). Services sign short-lived JWTs; the local
bootstrap token remains local and is never used at runtime. Hosted environments
require equivalent role provisioning before enabling namespace cleanup.

To include Rust checks, set `PASSWORDS_TEST_OPENBAO_RUST_BIN` to a compiled
passwords_outbound unit-test executable and set `DATABASE_URL` to an explicit disposable
metadata database when running the lifecycle regression. It runs all ignored Rust provider and import regressions serially against the
same disposable server, including namespace deletion acknowledgement and delayed
TOTP retirement with real metadata.

On first provisioning, bootstrap waits with bounded retries for a newly mounted
KV v2 backend to accept configuration. Existing configuration failures are not
retried or hidden.
