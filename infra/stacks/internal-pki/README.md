# Internal RPC PKI

The `dev` and `prod` Pulumi stacks issue separate roots and populate the
Doppler `dev` and `prd` configs respectively. The CA private key stays in
encrypted Pulumi state. Services receive a leaf certificate, its private key,
and the public CA bundle via their existing Doppler sync.

## Rollout

Use the repository’s Pulumi backend. Initialize the `dev` and `prod` stacks
with `pulumi stack init <stack>` on their first rollout. For each environment,
in order:

1. From this directory, apply `pulumi up --stack dev` or
   `pulumi up --stack prod` using a Doppler token authorized to manage the
   listed project configs. Wait for the Doppler sync to AWS Secrets Manager.
2. From `infra/stacks/authentication-service`, apply `pulumi up --stack <stack>`
   with `register_rpc_targets` disabled to provision the private endpoint.
3. Deploy the authentication image that listens on TCP 8445. After the new
   tasks are ready, set `authentication-service:register_rpc_targets: true`
   in the corresponding stack YAML on a deployment ref that contains the
   gRPC listener and apply
   `pulumi up --stack <stack>` from the authentication service stack again. Verify healthy NLB targets
   and a successful mTLS call from an allowed caller before switching
   callers in that environment. Disable registration before rolling back
   to a REST-only image.
4. From `infra/stacks/monitoring`, apply `pulumi up --stack prod` once for the
   organization-wide monitoring stack.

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
