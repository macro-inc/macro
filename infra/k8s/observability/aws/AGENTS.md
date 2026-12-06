# observability cluster: AWS layer

The AWS side of the observability EKS cluster (us-east-2), plus the us-east-1
Firehose stream production's CloudWatch Logs subscribe to and the `grafana`
subscription filter on each production log group no Pulumi stack owns
(`settings.firehose.unownedLogGroups`): OpenTofu written in Nix with terranix,
in its own flake. `README.md` lists what each module creates and the apply
steps; Kubernetes objects live in `../cluster`.

## Gotchas

- Agents never run `tofu apply`, `nix run .#bootstrap` or anything that writes
  to AWS; `plan` with read credentials is fine. Every apply needs the user's
  go-ahead.
- The VPC, ALB, listener, zone, alarm topic and host belong to the Pulumi
  `infra/stacks/observability` stack (`modules/existing.nix`): read them as
  data sources, never import, change or replace them.
- `settings.nix` holds every name, size and hostname and is the contract with
  `../cluster`; change values there, not in a module.
- No secret values in config or state: no `password`, `secret_string` or
  `aws_secretsmanager_secret_version`; let the AWS service own the secret
  (`manage_master_user_password`) and grant its ARN.
- Default tags use `project = observability-k8s`. Never tag a resource
  `project = observability`: `existing.nix` finds the Pulumi VPC and ALB by
  that tag, and a second match breaks every plan.
- Listener rule priorities 1 and 2 belong to Pulumi; the switch needs that
  stack's rule to drop the hostnames, not a lower priority here.
- Pod Identity roles trust session tags (cluster, namespace, service account);
  never disable session tags on an association. A new service account goes in
  `settings.serviceAccounts`, `modules/pod-identity.nix`, the README contract
  and the cluster layer.
- Buckets and RDS have `prevent_destroy`; a plan that replaces one is an error
  by design.
- A us-east-1 resource needs `provider = "aws.production"` or it lands in
  us-east-2. IAM is global and takes no provider.
- Generate repeated resources with Nix (`lib.mapAttrs`), not `count`;
  `for_each` only over a tofu variable.
- On an unowned log group this layer owns only the `grafana` filter; never
  touch its Datadog filter.

## Checks

From this directory (`git add` new files first, or Nix can't see them):

- `nix flake check` renders, `tofu validate`s each config offline and refuses
  secret-bearing resources; CI runs it as `Observability AWS layer`.
