# observability

The us-east-2 GoAlert host (GoAlert, Postgres, nginx, the Macro Alerts relay,
Alloy, CloudWatch agent) on one NixOS EC2 instance apart from production, plus
the ALB, certificate, DNS and buckets the observability cluster
(`infra/k8s/observability`) runs behind, and every Grafana dashboard and alert
as Nix data (`nixos/grafana-provisioning/`). [README](README.md) is the full
operations guide, with per-family recipes.

## Checks

- Here: `nix build --dry-run
  .#nixosConfigurations.observability.config.system.build.toplevel`.
- From `infra/`: `bun run check` (includes `bun test stacks/observability/deploy`).
- Relay post format: `python3 -m unittest test_macro_alerts_relay` in
  `nixos/goalert/`.

## Gotchas

- Host changes ship only through Deploy Observability (replaces the host, takes
  GoAlert down for minutes). Never run it, `pulumi up` or publish an image
  without explicit permission. Grafana changes ship with the cluster instead
  (`NOT_IMAGE_INPUTS` in `deploy/image-key.ts`).
- After changing `nixos/grafana.nix`, `nixos/backend-config.nix`,
  `nixos/grafana-provisioning/` or `nixos/ingest.alloy`, run `nix run .#render`
  in `infra/k8s/observability/cluster` and commit its output, or its CI fails.
- A prod warning/critical alert pair also needs its Datadog copy in
  `infra/stacks/monitoring/monitors/` by hand (a `recover` entry only where
  `prod-alerts.nix` says); new entries take the next free `panelId`, never renumbered. Shadow rules
  notify, never page. A new SLO service needs its target group tagged and
  `nix run .#backfill-alb` in `infra/k8s/observability/cluster`.
- A runtime setting runs `settings.ts` → `render.ts` (bump the schema version) →
  `nixos/read-user-data.py` → the consuming `.nix` file.
- A new host unit goes in `UNITS` in `deploy/smoke.ts` and the README
  `systemctl status` line; a new secret also in `smokeSecret` and `host.nix`'s
  `secretConsumers`. A file the image reads sits under `flake.*`, `nixos/` or
  `assets/` and outside `NOT_IMAGE_INPUTS`, or the image key test fails.
- The workflow refuses plans touching more than the instance, attachments and
  alarms; those need a reviewed, targeted `pulumi up` (README "Deploying").
- `pulumi preview` fails until an AMI is tagged for this checkout's source.
- Secrets come from this stack's own us-east-2 secret, copied from Doppler
  `observability/prd`, so the host never depends on production to boot.
- `host.nix` `dataUsers` uids own retained data; never reuse a removed uid.
- `nixos/goalert/apply-config.py` overwrites GoAlert's DB config on every
  start; `set-config` accepts invalid values silently (check the journal).
- Removing a contact point from `alerting.nix` doesn't delete it; list its uid
  in `deleteContactPoints`. `$VAR` expands only in contact point settings.
