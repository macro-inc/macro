# infra/k8s/observability/cluster

## What it is

What runs on the observability EKS cluster: nixidy modules rendered to
`manifests/prod/`, which Argo CD syncs from `main` automatically. Merging
here deploys. The [README](README.md) has the application list, bootstrap and
the contract with `../aws/`.

## Start here

- `modules/cluster.nix`, `env/prod.nix`: cluster facts, Application defaults,
  the Git target and prod values.
- `modules/platform/observability-namespace.nix`: the default-deny pattern.
- `modules/backends/endpoints.nix`: how modules reach Loki, Tempo and Mimir.
- `modules/grafana.nix`, `modules/edge.nix`, `modules/ingest.nix`: Grafana,
  the nginx front doors and Alloy ingest.
- `modules/derived-metrics/`, `modules/sampler/`: Datadog's derived metrics,
  trace sampling (`policies.nix`) and span metric dimensions (`dimensions.nix`).

## Scope

- Owns: Kubernetes objects on the cluster, Argo CD, chart pins.
- Not here: the cluster, IAM, Pod Identity and buckets → `../aws/`; the
  single-host stack, alert rules, SLOs and ported dashboards →
  `infra/stacks/observability`.

## Recipes

- Change anything: edit `modules/`, run `nix run .#render`, and commit
  `manifests/prod/` with it; never edit the manifests by hand.
- Bump a chart: change `version` in `charts/<repo>/<chart>/default.nix`, set
  `chartHash` to `""`, build `.#prod`, copy the hash from the error, render.
- Add a component: a module imported from `modules/default.nix`, its own
  Application in `observability` with its own NetworkPolicies (README,
  "Adding a component").
- Reach a backend: import `modules/backends/endpoints.nix` and label pods with
  its `clientLabels`; the backends' policies admit nothing else.
- Derived metrics: `modules/derived-metrics/spans.nix`, `logs.nix` or
  `errors.nix`, then render; change `infra/stacks/monitoring` too while
  Datadog still has the metric.
- Mimir recording rules go in `macro.backends.mimir.ruleNamespaces`
  (`nix run .#validate`); alert rules go in the host stack, never here.
- Host-stack changes to `grafana-provisioning/` (Datadog ports, SLOs,
  dashboards) also change this render: re-render with them. A new SLO target
  needs `nix run .#backfill-alb` once deployed.

## Checks

- `nix run .#check`: render matches `manifests/prod/` and validates (CI).
- If a module or chart changed: `nix run .#kind-smoke` (branch pushed).
- `nix fmt` for `.nix` files.

## Gotchas

- Never run `bootstrap`, `kubectl apply` or any `tofu` command against prod
  without the user's go-ahead for that action.
- Renders must be deterministic, or the drift check fails on every PR: turn
  off template-time certificates and random values.
- CI checks the render against `main` as of the run; if another change here
  merges first, re-render on the new `main`.
- The backends read `infra/stacks/observability/nixos/backend-config.nix`, and
  the host's Grafana, provisioning and ingest files feed this render:
  re-render and commit both.
- Pod Security is `baseline`: host-path pods get their own namespace
  (`alloy-node`). Pod Identity matches service account names fixed by `../aws/`.
- Applications have no resources finalizer: a deleted module's workloads stay.
- `kubernetesVersion` in `env/prod.nix` matches the cluster in `../aws/`.
- Backend replicas spread one per zone on zonal gp3 volumes; a drained node's
  replica can move only to the other node in its zone.
- Mimir is hand-written (`modules/backends/mimir.nix`); it pushes on `/api/v1/push`.
- Span metric latency is a native histogram (`traces_spanmetrics_latency`).
  Measure a new label's series first (50,000 per metric); never label by URL
  path, full host or id.
- Derived metrics are deltas: `sum_over_time`, never `rate` or `increase`
  (`modules/derived-metrics/MAPPING.md`).
- Grafana's contact point **Test** button sends even while `notify` is false.
- A ConfigMap holds 1 MiB: large rule sets get their own, listed in
  `grafana-alerting`'s `alsoFrom` (`modules/grafana.nix`).
- The query gateway has one write path, state history to Loki; open no others.

## Related

- `infra/stacks/observability/AGENTS.md`, `.agents/rules/infra/github-workflows.md`,
  [infrastructure guide](../../../../docs/development/infrastructure.md)
