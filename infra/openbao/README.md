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
`setting_up`, retried with backoff. To bootstrap dev, run "Provisioning one
team" below with `--provisioner-public-key "$public_key" --provisioner-issuer
"$issuer" --provisioner-alg ES256` added.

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

Once per environment, the document storage service's Doppler config
(`cloud-storage-service/dev`, and `prd` for production) must hold
`PASSWORDS_JWT_ISSUER` and `PASSWORDS_JWT_KMS_KEY_ID`; the service does not
start without them. The vault address is not in Doppler: it is the typed
`OpenBaoServiceUrl` in `macro_service_urls`. `PASSWORDS_JWT_KMS_KEY_ID` is the ARN of the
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

`--jwt-public-key` and `--jwt-alg` repeat, and each run replaces what the
team roles and the `macro-lifecycle` mount trust, so a key change needs no
outage for vault reads and writes. The scoped provisioner signs with the same
key as the rest of the service, so every run also re-applies `bootstrap_root`
with the new key as the provisioner's: its mount trusts the new key from the
same step as the team mounts. Every step needs explicit permission:

1. Create the new key (a `pulumi up` of the openbao stack).
2. Provision every team with both keys: `--jwt-public-key old.pem
   --jwt-public-key new.pem`, with `--jwt-alg` for each key's algorithm
   (`RS256` for the old RSA key, `ES256` for a KMS key). On every run add
   `--provisioner-public-key new.pem --provisioner-issuer "$issuer"
   --provisioner-alg ES256`, so `bootstrap_root` gets the KMS public key with
   `provisioner_algorithms=["ES256"]` and re-renders the provisioner policy
   with both team keys. For the one-time move off the RSA key, its public half
   is `doppler secrets get PASSWORDS_JWT_SIGNING_KEY -p cloud-storage-service
   -c dev --plain | openssl pkey -pubout`.
3. Point the document storage service at the new key in Doppler
   (`PASSWORDS_JWT_KMS_KEY_ID`; remove `PASSWORDS_JWT_SIGNING_KEY` if it is
   still set) and deploy it.
4. Check a vault read, a write and a verification code.
5. Provision every team again with only the new key and its algorithm, and the
   same provisioner flags, then schedule the old KMS key's deletion (or shred
   the old RSA key).

From step 2 until step 3 the old service's provisioner logins are denied, and
from step 3 until step 5 the policy pins both team keys while the provisioner
writes only its own, so its writes are denied. New teams' setups wait in
`setting_up` and retry with backoff, finishing once step 5 has run.

## Provisioning one team

1. Open the [operator tunnel](../stacks/openbao/README.md#operator-tunnel).
   It listens on local port 18443.
2. Read the public key and the issuer as shown above.
3. Run the provisioning with the root token from Doppler `openbao/dev`, passed
   in the environment only:

   ```sh
   doppler run -p openbao -c dev --only-secrets OPENBAO_ROOT_TOKEN -- \
     sh -c 'BAO_TOKEN="$OPENBAO_ROOT_TOKEN" exec python3 infra/openbao/provision.py \
       --connect 127.0.0.1:18443 --team-id "$0" \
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
