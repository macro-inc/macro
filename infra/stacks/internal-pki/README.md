# Internal RPC PKI

The `dev` and `prod` Pulumi stacks issue separate roots and populate the
Doppler `dev` and `prd` configs respectively. Each CA uses a protected
P-256 signing key held in AWS KMS. KMS signs the five-year root and each
one-year service certificate. Pulumi stores the public root and encrypts
the leaf private keys in state. Services receive their leaf certificate,
key, and CA bundle via the existing Doppler sync.

## Rollout

0. Use the repository’s Pulumi backend. Initialize each stack with
   `pulumi stack init <stack>` on its first rollout. Install the dependencies
   with Bun and use Node.js for Pulumi. Set `signingPrincipalArn` to the
   authorized IAM role or user that will run this stack with
   `pulumi config set signingPrincipalArn <iam-arn> --stack <stack>`. Commit
   the resulting `Pulumi.<stack>.yaml` before the first apply. The stack
   requires this value per environment. Use the same AWS credentials
   for Pulumi and the Node SDK. The principal needs permission to manage
   the key and its policy and write the Doppler values. The key policy grants
   it `kms:GetPublicKey` and signing with `ECDSA_SHA_256`.
   [OpenBao deployment principal](../openbao/account.ts).
   [Pulumi TypeScript runtime guide](https://www.pulumi.com/docs/iac/languages-sdks/javascript/).
1. Run `pulumi up --stack dev` or `pulumi up --stack prod` from this
   directory, then wait for Doppler to sync the values to AWS Secrets
   Manager. This manual apply must reach an environment before the
   automatic deploy of any image that reads `INTERNAL_RPC_*` does: in dev,
   before that change merges (Deploy on Push applies it); in prod, before
   the release that carries it. Such a service fails startup without them.
2. The authentication stack applies automatically in dev on merge through
   Deploy on Push and in prod at the next release. It provisions the
   internal NLB, its TCP target group and listener on 8445, the NLB security
   group and its rules, ingress on the auth task security group, and the
   private Route53 zone and alias record. The new auth task definition
   causes a rolling redeploy. This infrastructure alone may land before the
   PKI apply: targets stay unregistered while `register_rpc_targets` is
   false, and `register_rpc_targets` stays false in an environment until
   step 1 has reached it.
3. Deploy the authentication image that listens on TCP 8445. After the new
   tasks are ready, set `authentication-service:register_rpc_targets: true`
   in the corresponding stack YAML on a deployment ref that contains the
   gRPC listener. Apply `pulumi up --stack <stack>` from
   `infra/stacks/authentication-service` to register the targets. Verify
   healthy targets and a successful mTLS call from an allowed caller before
   switching callers in that environment. Disable registration before
   rolling back to a REST-only image.
4. From `infra/stacks/monitoring`, manually apply `pulumi up --stack prod`
   once for the organization-wide monitoring stack.

## Renewal

Run `pulumi up --stack <stack>` here during the last 60 days of a leaf's
validity. Wait for secret sync, then roll the affected workloads so their
tasks read the new credentials. Check that the reported time to expiry
increases and that newly started tasks can connect. Run this maintenance
before the 30-day paging threshold. CI also checks credentials for callers
that have yet to emit the expiry gauge.

## Certificate tests

`bun run --cwd infra test:internal-pki` tests issuance, renewal with an
in-memory signer, and parity between `doppler-projects.ts` and active
`internal_rpc` entries in `.github/services-config.json`. When adding a new
service identity, update both `doppler-projects.ts` and the service's
`internal_rpc` entry in `.github/services-config.json` together. The Cloud
Storage CI check runs a Rust handshake when the PKI or RPC implementation
changes. From the repository root, run that test by piping in fresh test
credentials.

```sh
bun infra/stacks/internal-pki/interop-fixture.ts |
  cargo test -p macro_rpc --lib tls::test::kms_provider_leaf_round_trip -- --exact --ignored
```

## Follow-ups

- Use a dedicated PKI operator role as the signing principal to limit access
  to certificate issuance.
- Plan CA rotation before year four. A leaf needs a full year of CA
  validity. Provision a second protected key and root, publish both roots,
  and roll workloads before switching signers. Retire the old root after
  workloads pick up their replacement leaves.
- Normal renewal preserves a leaf's private key. For a deliberate key
  rotation, apply `pulumi up --stack <stack> --replace '<leaf-URN>'`.
  Wait for both Doppler values to sync before rolling the workloads.
