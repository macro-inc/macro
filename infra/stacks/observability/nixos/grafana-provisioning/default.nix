# Everything Grafana provisions, as plain data: datasources, dashboards, alert
# rules, contact points and the notification policy. The observability
# cluster's Grafana (`infra/k8s/observability/cluster`) imports it; the NixOS
# host no longer runs Grafana, and its image does not read this directory.
#
# What depends on where Grafana runs is a parameter:
# - `goalertUrl`: GoAlert's base URL, without a trailing slash.
# - `datasourceUrls`: the `prometheus`, `loki` and `tempo` query endpoints.
#
# Grafana itself must also have, wherever it runs:
# - `GRAFANA_ALERT_TOPIC_ARN`, `GOALERT_GRAFANA_KEY` and
#   `GOALERT_GRAFANA_NOTIFY_KEY` in its environment; the contact points expand
#   them;
# - AWS credentials from the default chain that can read CloudWatch in
#   us-east-1 and publish to that SNS topic in us-east-2.
{
  lib,
  goalertUrl,
  datasourceUrls,
}:
let
  dashboard = file: import file { inherit lib; };
  dev = dashboard ./dashboards.nix;
  aws = import ./aws { inherit lib; };
  slo = dashboard ./slo/dashboards.nix;
  connect = dashboard ./connect.nix;
  connector = import ./connector.nix { inherit lib; };
  fromDatadog = import ./datadog-dashboards { inherit lib; };
  provider = name: files: {
    inherit name files;
    folder = "Macro";
  };
in
{
  datasources = import ./datasources.nix { urls = datasourceUrls; };

  # Grafana `alerting` provisioning documents: `contactPoints`, `policies`, `rules`.
  alerting = import ./alerting.nix { inherit lib goalertUrl; };

  # One dashboard provider each, in the order the host has always listed them
  # (its system's store path depends on it). `files` is a list of
  # { name = "<file>.json"; dashboard = <dashboard JSON>; }.
  dashboards = [
    (provider "macro-email-focus" [
      {
        name = "email-focus-rollout.json";
        dashboard = dashboard ./email-focus-dashboard.nix;
      }
    ])
    (provider "macro-prod-alerts" [
      {
        name = "prod-alerts.json";
        dashboard = dashboard ./prod-alerts-dashboard.nix;
      }
    ])
    (provider "macro-postgres-queries" [
      {
        name = "postgres-queries.json";
        dashboard = dashboard ./database-queries-dashboard.nix;
      }
    ])
    (provider "macro-postgres" [
      {
        name = "postgres.json";
        dashboard = dashboard ./database-dashboard.nix;
      }
    ])
    (provider "macro-computers-fleet" [
      {
        name = "computers-fleet.json";
        dashboard = dashboard ./computers-dashboard.nix;
      }
      {
        name = "firecracker-capacity.json";
        dashboard = dashboard ./firecracker-capacity-dashboard.nix;
      }
    ])
    (provider "macro-agents" [
      {
        name = "agents.json";
        dashboard = dashboard ./agents-dashboard.nix;
      }
    ])
    (provider "macro-run-local" [
      {
        name = "run-local.json";
        dashboard = dashboard ./local-dashboard.nix;
      }
    ])
    (provider "macro-ci" [
      {
        name = "ci.json";
        dashboard = dashboard ./ci-dashboard.nix;
      }
    ])
    # Local builds and checks, from mj (tooling/mj). Plain JSON, so the local
    # lgtm collector mounts the same file (docker/docker-compose.yml).
    (provider "macro-builds" [
      {
        name = "builds.json";
        dashboard = builtins.fromJSON (builtins.readFile ./builds-dashboard.json);
      }
    ])
    # The on-call home dashboard: Grafana's home page in the cluster
    # (`dashboards.default_home_dashboard_path`).
    (provider "macro-home" [
      {
        name = "home.json";
        dashboard = slo.home;
      }
    ])
    (provider "macro-slo" [
      {
        name = "slo.json";
        dashboard = slo.slo;
      }
    ])
    (provider "macro-apm" [
      {
        name = "apm-services.json";
        dashboard = dashboard ./apm/services.nix;
      }
      {
        name = "apm-service.json";
        dashboard = dashboard ./apm/service.nix;
      }
    ])
    # Macro Connect's connector service, in its own folder: Home routes to
    # Metrics, Logs and Traces (connect.nix, connector.nix).
    (
      (provider "macro-connector" [
        {
          name = "connect-home.json";
          dashboard = connect.home;
        }
        {
          name = "connect-metrics.json";
          dashboard = connector.dashboard;
        }
        {
          name = "connect-logs.json";
          dashboard = connect.logs;
        }
        {
          name = "connect-traces.json";
          dashboard = connect.traces;
        }
        {
          name = "connector.json";
          dashboard = connector.legacy;
        }
      ])
      // {
        folder = "Connect";
      }
    )
    (provider "macro-errors" [
      {
        name = "error-tracking.json";
        dashboard = (import ./error-tracking.nix { inherit lib; }).dashboard;
      }
    ])
    # Who pushed the observability cluster into a limit; the cluster's limit
    # alerts link its panels.
    (provider "macro-telemetry-limits" [
      {
        name = "telemetry-limits.json";
        dashboard = (import ./telemetry-limits.nix { inherit lib; }).dashboard;
      }
    ])
    # Grafana's own speed, from its metrics and request log.
    (provider "macro-grafana" [
      {
        name = "grafana-performance.json";
        dashboard = dashboard ./grafana-performance.nix;
      }
    ])
    (provider "macro" [
      {
        name = "dev.json";
        dashboard = dev.dev;
      }
      {
        name = "database.json";
        dashboard = dev.database;
      }
    ])
    # CloudWatch views of every AWS service we run (./aws), in their own folder.
    ((provider "macro-aws" aws.files) // { folder = "AWS"; })
  ]
  # Datadog's dashboards, ported: a provider (so a ConfigMap) each, which
  # keeps every ConfigMap well under Kubernetes' 1 MiB.
  ++ map (
    file: provider "macro-dd-${lib.removeSuffix ".json" file.name}" [ file ]
  ) fromDatadog.dashboards;
}
