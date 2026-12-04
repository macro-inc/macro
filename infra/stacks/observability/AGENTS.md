# observability

## What it is

The us-east-2 GoAlert host (GoAlert, its Postgres, nginx, the Macro Alerts
relay, Alloy and the CloudWatch agent) on one NixOS EC2 instance, apart from
production. It also owns the ALB, certificate, DNS and buckets the observability
cluster (`infra/k8s/observability`) runs Grafana, Loki, Tempo and Mimir behind,
and every Grafana dashboard and alert as Nix data. `README.md` is the full
operations guide.

## Start here

- `nixos/host.nix`: boot order, retained volume, stable uids, service hardening.
- `nixos/goalert.nix`, `nixos/proxy.nix`, `nixos/host-telemetry.nix`: units and
  their credentials.
- `nixos/grafana-provisioning/default.nix`: every dashboard, alert rule, contact
  point and datasource. Only the cluster's Grafana imports it (with
  `nixos/grafana.nix`, `nixos/backend-config.nix`, `nixos/ingest.alloy`).
- `index.ts`: VPC, ALB, certificate, DNS, alarms, host role and user data.
- `deploy/`: the Deploy Observability workflow's steps (`deploy/release.ts`).

## Recipes

Per-family details: README "Provisioned dashboards and alerts".
- Prod alert rule: `nixos/grafana-provisioning/prod-alerts.nix`, plus its
  Datadog copy in `infra/stacks/monitoring/monitors/` by hand. New entries take
  the next free `panelId`; never renumber (notifications link to it).
- Datadog shadows: `nixos/grafana-provisioning/datadog/` (monitors) and
  `datadog-dashboards/` (dashboards), one file per Datadog source. Shadow rules
  notify, never page; render the cluster to refresh each `MAPPING.md`.
- SLOs: `nixos/grafana-provisioning/slo/objectives.nix`; response steps in
  `docs/runbooks/slo.md`. A new service also needs its target group tagged and
  `nix run .#backfill-alb` in `infra/k8s/observability/cluster`.
- CI and run_local queries: `ci-report.json` / `local-report.json` in
  `nixos/grafana-provisioning/`, shared with `scripts/ci-report.ts`.
- New dashboard: a file taking `{ lib }`, listed in `dashboards` in
  `nixos/grafana-provisioning/default.nix` (AWS ones under its `aws/`).
  Addresses and URLs are parameters of that file, never values in the data.
- Runtime setting: `settings.ts` → `render.ts` (bump schema version) →
  `nixos/read-user-data.py` → the consuming `.nix` file.
- Host secret: `assets/refresh-secrets.py` → `LoadCredential` in the unit →
  README secret list, `smokeSecret` in `deploy/smoke.ts`, and
  `secretConsumers` in `host.nix`.
- New host unit: `UNITS` in `deploy/smoke.ts` and the README `systemctl status`
  line (`deploy/deploy.test.ts` checks both). A new smoke resource needs its
  delete in `cleanupSmoke`.
- Upgrade GoAlert: `version` and hashes in `nixos/goalert/package.nix`.

## Checks

From this directory:
- `nix build --dry-run .#nixosConfigurations.observability.config.system.build.toplevel`
- `nix fmt -- <changed .nix files>`; `python3 -m py_compile` on changed Python.
- `python3 -m unittest test_macro_alerts_relay` from `nixos/goalert/` when the
  relay's post format changes.

From `infra/`: `bun run check` (includes `bun test stacks/observability/deploy`),
then Biome on changed `.ts`.

## Gotchas

- Host changes ship only through Deploy Observability (replaces the host, takes
  GoAlert down for minutes). Never run it, `pulumi up` or publish an image
  without explicit permission. Grafana changes ship with the cluster instead
  (`NOT_IMAGE_INPUTS` in `deploy/image-key.ts`).
- After changing `nixos/grafana.nix`, `nixos/backend-config.nix`,
  `nixos/grafana-provisioning/` or `nixos/ingest.alloy`, run `nix run .#render`
  in `infra/k8s/observability/cluster` and commit its output, or its CI fails.
- A new file the image reads must sit under `flake.nix`, `flake.lock`, `nixos/`
  or `assets/` and outside `NOT_IMAGE_INPUTS`, or the image key test fails.
- The workflow refuses plans touching more than the instance, attachments and
  alarms; those need a reviewed, targeted `pulumi up` (README "Deploying").
- `pulumi preview` fails until an AMI is tagged for this checkout's source.
- Secrets come from this stack's own us-east-2 secret, copied from Doppler
  `observability/prd`, so the host never depends on production to boot.
- `host.nix` `dataUsers` uids own retained data; never reuse a removed uid.
- `nixos/goalert/apply-config.py` overwrites GoAlert's DB config on every start;
  `set-config` accepts invalid values silently (check the journal).
- Removing a contact point from `alerting.nix` doesn't delete it; list its uid
  in `deleteContactPoints`. `$VAR` expands only in contact point settings.

## Related

- [README](README.md) · `infra/k8s/observability/` · `docs/runbooks/slo.md`
