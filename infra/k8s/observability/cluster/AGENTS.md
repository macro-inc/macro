# observability cluster: Kubernetes layer

What runs on the observability EKS cluster: nixidy modules rendered to
`manifests/prod/`, which Argo CD syncs from `main` automatically, so merging
here deploys. `README.md` has the application list, bootstrap and the
contract with `../aws/`; alert rules, SLOs and dashboards live in
`infra/stacks/observability`.

## Gotchas

- Never run `bootstrap`, `kubectl apply` or any `tofu` command against prod
  without the user's go-ahead for that action.
- Edit `modules/`, run `nix run .#render` and commit `manifests/prod/` with it;
  never edit the manifests by hand. Renders must be deterministic (no
  template-time certificates or random values) or the drift check fails.
- CI checks the render against `main` as of the run; if another change here
  merges first, re-render on the new `main`. Host-stack changes to
  `grafana-provisioning/` and `nixos/backend-config.nix` feed this render too.
- Bump a chart by setting `chartHash` to `""`, building `.#prod`, and copying
  the hash from the error.
- A new component is its own Application with its own NetworkPolicies
  (README, "Adding a component"). Backends admit only pods with the
  `clientLabels` of `modules/backends/endpoints.nix`.
- Pod Security is `baseline` (`forgejo`: `restricted`): host-path pods get
  their own namespace (`alloy-node`). Pod Identity matches service account names fixed by
  `../aws/`; `kubernetesVersion` in `env/prod.nix` matches the cluster there.
- Applications have no resources finalizer: a deleted module's workloads stay.
- Backend replicas spread one per zone on zonal gp3 volumes; a drained node's
  replica can move only to the other node in its zone.
- Loki queries share the ingesters' memory: cap `max_concurrent`,
  `tsdb_max_query_parallelism` and `max_chunk_batch_size`, not just the limit.
- Mimir is hand-written (`modules/backends/mimir.nix`). Recording rules go in
  `macro.backends.mimir.ruleNamespaces` (`nix run .#validate`); alert rules go
  in the host stack, never here.
- Span metric latency is a native histogram (`traces_spanmetrics_latency`).
  Measure a new label's series first (50,000 per metric); never label by URL
  path, full host or id.
- Derived metrics are deltas: `sum_over_time`, never `rate` or `increase`
  (`modules/derived-metrics/MAPPING.md`). Change `infra/stacks/monitoring` too
  while Datadog still has the metric. A new SLO target needs
  `nix run .#backfill-alb` once deployed.
- Grafana's contact point **Test** button sends even while `notify` is false.
- A ConfigMap holds 1 MiB: large rule sets get their own, listed in
  `grafana-alerting`'s `alsoFrom` (`modules/grafana.nix`).
- The query gateway has one write path, state history to Loki; open no others.

## Checks

- `nix run .#check` (render matches `manifests/prod/` and validates; CI).
- If a module or chart changed: `nix run .#kind-smoke` (branch pushed).
