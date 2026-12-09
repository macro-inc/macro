# Hosted Passwords provisioning (dev)

Provision one team in the hosted dev OpenBao by hand. Once the scoped
provisioner identity is bootstrapped (below), the document storage service sets
up each team's vault itself on its first write. Runs are
idempotent: a repeat run keeps existing values and versions and reapplies the
mounts, policies, and roles. Each run first applies the root-level setup
(`bootstrap_root`, below), then the team.

## Root bootstrap and the scoped provisioner

`bootstrap_root` (root token, every `provision.py` run) sets the
`x-macro-audit-id` audit header, the `macro-lifecycle` JWT mount and its
templated `passwords-lifecycle` policy (each team's lifecycle token may read and
delete only `team-<its team_id claim>`), and, given `--provisioner-public-key`
and `--provisioner-issuer`, the scoped provisioner's identity: JWT mount
`macro-provisioner`, role `provisioner`, and root policy `openbao-provisioner`.

The provisioner runs inside the document storage service
(`OpenBaoVaultSetup` in `crates/passwords/passwords`). It signs its login JWT (`sub` and
`aud` `macro-openbao-provisioner`, 60 seconds) with its Passwords key and
issuer (the KMS key below, ES256), so pass that same public key and issuer as
`--provisioner-public-key` and `--provisioner-issuer`, with
`--provisioner-alg ES256` (`bootstrap_root`'s `provisioner_algorithms`). Until
this runs, the service's provisioner logins are denied and team setups wait in
`setting_up`, retried with backoff. To bootstrap dev, add
`--provisioner-public-key "$1" --provisioner-issuer "$2" --provisioner-alg ES256`
inside the quoted `sh -c` command in "Provisioning one team" below.

That policy (`render_provisioner_policy`) lets the provisioner create `team-*`
namespaces and set up their mounts, JWT auth, policy, and roles with every
parameter pinned, including the trusted public keys and issuer. It cannot read
or write values, delete anything, or write root policies. `+/` matches every
child namespace, so root must hold only `team-*` children. OpenBao 2.7.2 matches
a list parameter only against a whole allowed list, and never matches JSON
numbers, so the policy pins nested lists and the provisioning sends numbers as
strings.

The provisioner runs `provision_team(..., overwrite=False)`, ported to Rust in
the service; change both together. It creates only
what is missing (the lifecycle role before the namespace, so every namespace is
erasable), verifies what exists, and raises `Incompatible` without writing when
something differs. Operators' runs use `overwrite=True`. Fixture tests:
"Provisioner fixture tests" below.

Once per environment, the document storage service's dev Doppler config
(`cloud-storage-service/dev`) must hold `OPENBAO_ADDRESS`,
`PASSWORDS_JWT_ISSUER`, and `PASSWORDS_JWT_KMS_KEY_ID`, set together because
the service refuses a partial set. `PASSWORDS_JWT_KMS_KEY_ID` is the ARN of the
asymmetric KMS key the service signs ES256 JWTs with: the
`passwordsJwtKmsKeyArn` output of the openbao stack. It is not a secret, and no
private key exists outside KMS. The roles trust that key's public half, which
the stack exports (operators can't call `kms:GetPublicKey` themselves):

```sh
umask 077
public_key=$(mktemp)
pulumi stack output passwordsJwtPublicKeyPem --stack macro-inc/dev \
  --cwd infra/stacks/openbao > "$public_key"
issuer=$(doppler secrets get PASSWORDS_JWT_ISSUER -p cloud-storage-service -c dev --plain)
```

## Changing the signing key

The team JWT mounts and the root `macro-lifecycle` mount can trust both
signers during a rolling deploy. The root `macro-provisioner` mount trusts one
key, and its policy pins the exact key and algorithm lists DSS can write to a
team JWT config. Each DSS version writes a singleton list. Create-only setup
also rejects an existing dual-key config. Drain setups before dual trust and
defer writes that would start new setups until the active signer and all configs
agree on a singleton. Every step needs explicit permission.

1. Prepare the new key and preflight the rollout. For RSA-to-ES256, use the
   protected signing key from the openbao stack. Export its public PEM and ARN,
   and verify that the actual DSS task role can call `kms:Sign` with
   `ECDSA_SHA_256` and `kms:GetPublicKey`. For a later KMS rotation, declare
   a second protected, retained `ECC_NIST_P256` / `SIGN_VERIFY` key in the stack
   with its own ARN and public PEM outputs. Keep both keys and grant the DSS
   role temporary permission in both key policies and its identity policy.
   The environment alias can point at only one key. If using alias-based IAM
   conditions, authorize a second rotation alias until the old key is retired.
   Inventory existing vault namespaces. Hold team creation and writes that
   could start vault setup while the current DSS drains queued and in-flight
   setups. Confirm no teams are eligible for backfill and no setups remain in
   `setting_up`, including scheduled retries. Every DSS task runs the
   setup-resume worker, including validation tasks. Keep those entry points
   closed through the rollback window so the workers have no setup work.
   If you cannot drain safely, use a maintenance window. Stop and drain DSS,
   switch to the new singleton configuration, then start the new DSS image.
   Use the same outage procedure to restore the old singleton if rolling back.
2. Reapply every existing team and the lifecycle mount with both public keys.
   Repeat `--jwt-public-key` for the two PEMs and `--jwt-alg` for each distinct
   algorithm (RS256 and ES256 for the RSA transition, ES256 alone for KMS
   rotation). Pass `--provisioner-public-key new.pem --provisioner-issuer "$issuer"
   --provisioner-alg ES256` to switch the provisioner login and pin the dual-key
   team config. Bootstrap checks the provisioner PEM with the local `openssl`
   command before contacting OpenBao. For RSA-to-ES256, extract only the public
   half with `doppler secrets get PASSWORDS_JWT_SIGNING_KEY -p cloud-storage-service
   -c dev --plain | openssl pkey -pubout`.
3. Set `PASSWORDS_JWT_KMS_KEY_ID` to the new key ARN and roll out DSS. Keep
   `PASSWORDS_JWT_SIGNING_KEY` through the rollout and rollback window so the
   previous image can still start. For later KMS rotations, retain the previous
   ARN and its permissions for rollback. Verify fresh team and lifecycle logins,
   a vault read and write, a TOTP code, and a provisioner login. Verify the
   signing key and task role in CloudTrail.
4. Keep dual trust during the rollback window. If rolling back, restore the
   previous signer settings and image and reapply every team and lifecycle
   config with the old key and algorithm alone. Restore the provisioner login
   and pinned write policy for that same singleton (RS256 for RSA rollback).
   Reconcile any new-key-only or partially configured namespaces and check
   fresh logins and a new setup before resuming provisioning.
5. After the rollback window, reapply every team and lifecycle config with
   only the new public key and ES256. Use the same new provisioner flags so
   its policy pins the singleton. Validate a new setup before resuming
   automatic provisioning. Then remove `PASSWORDS_JWT_SIGNING_KEY`, or for
   later rotations remove the old KMS permissions and schedule key retirement.

### Greenfield production

For a vault with no existing teams, run the root bootstrap with the new KMS
public PEM and ES256 alone. Run this from the repository root on an approved
host that can reach
`https://openbao.macro-internal.com` over verified TLS. Load the production
root token into `BAO_TOKEN` from its approved store and export
`PASSWORDS_JWT_ISSUER` to the issuer DSS will use.

```sh
(
set -e
umask 077
public_key=$(mktemp)
trap 'rm -f -- "$public_key"' EXIT
pulumi stack output passwordsJwtPublicKeyPem --stack macro-inc/prod \
  --cwd infra/stacks/openbao > "$public_key"
PYTHONPATH=infra/openbao PUBLIC_KEY_FILE="$public_key" python3 - <<'PY'
import os
from pathlib import Path
from urllib.request import ProxyHandler, build_opener

from openbao_provisioning import NoRedirect, OpenBaoClient, bootstrap_root

key = Path(os.environ["PUBLIC_KEY_FILE"]).read_text()
issuer = os.environ["PASSWORDS_JWT_ISSUER"]
client = OpenBaoClient(
    "https://openbao.macro-internal.com",
    os.environ["BAO_TOKEN"],
    build_opener(ProxyHandler({}), NoRedirect()),
)
bootstrap_root(client, [key], issuer, ["ES256"], key, issuer, ["ES256"])
PY
)
```

Configure all three DSS settings together and verify logins and a new setup.
To roll back to an RSA-only DSS
image while leaving Passwords disabled, remove `OPENBAO_ADDRESS`,
`PASSWORDS_JWT_ISSUER`, and `PASSWORDS_JWT_SIGNING_KEY` from that image's
environment. With only some of those settings present, the old image refuses
to start.

## Provisioning one team

1. Open the [account vault operator tunnel](../stacks/openbao/README.md#reaching-a-node)
   on `127.0.0.1:28443`. For legacy vault maintenance only, use the
   [legacy operator tunnel](../stacks/openbao/README.md#operator-tunnel) on
   `127.0.0.1:18443`. In step 3, substitute that address for `--connect` and
   `OPENBAO_ROOT_TOKEN` for the account token in both places.
2. Read the KMS public key and the issuer as shown above. If the running DSS
   still uses RSA, extract its public PEM as described in "Changing the signing
   key" and use `RS256` for `--jwt-alg` and, when bootstrapping the provisioner,
   `--provisioner-alg`.
3. Run provisioning with the account vault root token from Doppler
   `openbao/dev`, passed in the environment only.

   ```sh
   doppler run -p openbao -c dev --only-secrets OPENBAO_ACCOUNT_ROOT_TOKEN -- \
     sh -c 'BAO_TOKEN="$OPENBAO_ACCOUNT_ROOT_TOKEN" exec python3 infra/openbao/provision.py \
       --connect 127.0.0.1:28443 --team-id "$0" \
       --jwt-public-key "$1" --jwt-alg ES256 --jwt-issuer "$2"' \
     <team-uuid> "$public_key" "$issuer"
   rm "$public_key"
   ```

It prints only the namespace it provisioned. The roles disable JWT clock
leeway, so the document storage service and the vault must keep synchronized
clocks (both use Amazon Time Sync).

## Provisioner fixture tests

`test_provisioner_fixture.py` runs the scoped provisioner against a disposable
OpenBao 2.7.2, through its real JWT login. The dev server can't enable audit
devices by API, so declare the redacting one in a config file:

```sh
printf 'audit "file" "passwords" {\n  options {\n    file_path = "stdout"\n    log_raw = "false"\n  }\n}\n' > audit.hcl
docker run -d --name <fixture> -p 127.0.0.1:<port>:8200 -v "$PWD/audit.hcl:/fixture/audit.hcl:ro" \
  -e BAO_DEV_ROOT_TOKEN_ID=root quay.io/openbao/openbao:2.7.2 \
  server -dev -dev-listen-address=0.0.0.0:8200 -config=/fixture/audit.hcl
OPENBAO_FIXTURE_ADDRESS=http://127.0.0.1:<port> OPENBAO_FIXTURE_ROOT_TOKEN=root \
  python3 -m unittest discover -s infra/openbao -p 'test_provisioner_fixture.py'
```

Remove the container afterwards.
