# Internal RPC PKI

The `dev` and `prod` Pulumi stacks issue separate roots and populate the
Doppler `dev` and `prd` configs respectively. Each CA uses a protected
P-256 signing key held in AWS KMS. KMS signs the five-year root and each
one-year service certificate. Pulumi stores the public root and encrypts
the leaf private keys in state. Services receive their leaf certificate,
key, and CA bundle via the existing Doppler sync.

## Rollout

Every deploy applies this stack for its environment before any service
(`deploy_all_services.yml`, "Apply platform stacks", after
`doppler-projects`), so a new service identity in `doppler-projects.ts` gets
its leaf, written to its Doppler config, on the first deploy that carries it:
dev on merge, prod at the next release. The step refuses a plan that would
delete or replace a resource.

- `signingPrincipalArns` (per stack, in `Pulumi.<stack>.yaml`) lists who
  may sign with the CA key: the operators who run the stack by hand and the
  deploy's principal. The key policy grants them `kms:GetPublicKey` and
  signing with `ECDSA_SHA_256`. Signing retries for a few minutes while a
  policy change that just granted it propagates. CI's Pulumi token can
  already read every leaf key from this stack's state, so CI signing adds no
  access it lacked.
- `doppler:dopplerToken` (secret, per stack) writes the Doppler values; it is
  the `doppler-projects` stack's token.
- By hand: `pulumi up --stack <stack>` from this directory, with Node.js for
  Pulumi and the same AWS credentials for Pulumi and the Node SDK, as one of
  the signing principals.
  [Pulumi TypeScript runtime guide](https://www.pulumi.com/docs/iac/languages-sdks/javascript/).
- The authentication stack applies automatically in dev on merge through
  Deploy on Push and in prod at the next release. It provisions the
  internal NLB, its TCP target group and listener on 8445, the NLB security
  group and its rules, ingress on the auth task security group, and the
  private Route53 zone and alias record, and registers the authentication
  service tasks directly in the RPC target group.
- From `infra/stacks/monitoring`, apply `pulumi up --stack prod` once for the
  organization-wide monitoring stack.

## Renewal

A deploy renews a leaf in the last 60 days of its validity (or run
`pulumi up --stack <stack>` here). Wait for secret sync, then roll the
affected workloads so their tasks read the new credentials. Check that the reported time to expiry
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
  just rust-test -p macro_rpc --lib tls::test::kms_provider_leaf_round_trip -- --exact --ignored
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
