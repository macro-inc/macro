# Internal RPC PKI

The `dev` and `prod` Pulumi stacks issue separate roots and populate the
Doppler `dev` and `prd` configs respectively. The CA private key stays in
encrypted Pulumi state. Services receive a leaf certificate, its private key,
and the public CA bundle via their existing Doppler sync.

## Rollout

Use the repository’s Pulumi backend. Initialize the `dev` and `prod` stacks
with `pulumi stack init <stack>` on their first rollout.

1. Before deploying the gRPC-enabled authentication image in an environment,
   run `pulumi up --stack dev` or `pulumi up --stack prod` from this
   directory. The manual PKI apply writes the Doppler values. Wait for
   Doppler to sync them to AWS Secrets Manager.
2. The authentication stack applies automatically in dev on merge through
   Deploy on Push and in prod at the next release. It provisions the
   internal NLB, its TCP target group and listener on 8445, the NLB security
   group and its rules, ingress on the auth task security group, and the
   private Route53 zone and alias record. The new auth task definition
   causes a rolling redeploy. Targets stay unregistered while
   `register_rpc_targets` is false, so this can happen before the PKI apply.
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

Plan CA rotation before the five-year root expires. Distribute a bundle with
both roots and roll the workloads before issuing leaves under the new root.
Remove the old root from the bundle only after the workloads use the new
leaves. The CA resources are protected against accidental deletion.
