# infra/stacks/monitoring/monitors/firecracker.ts
#
# The Firecracker host agent's own metrics (`firecracker_host.*`) go only to
# the host's Datadog agent today, and none of these monitors is deployed to
# Datadog. The monitors on the agent's metrics are not ported: the cluster has
# no series for them and no labels to write the rules against until the host
# sends them. The memory one reads agent-harness-service's gauges, and the
# restore latency one a metric derived from the agent's spans.
{ q, appMetrics, ... }:
let
  monitor =
    attrs:
    {
      datadogId = null;
      route = "page";
      environment = "prod";
      service = "firecracker-host";
    }
    // attrs;
  hostAgent =
    resource: name: what:
    monitor {
      monitor = resource;
      inherit name;
      route = "notify";
      status = "not-ported";
      reason = "Reads the host agent's ${what}, which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels.";
    };
in
{
  source = "monitors/firecracker.ts";
  interval = "1m";
  monitors = [
    (monitor {
      monitor = "firecracker-golden-secret-refused";
      name = "[PROD] Firecracker golden secret scan refused";
      status = "not-ported";
      reason = "Reads the host agent's `firecracker_host.golden.builds` counter, which reaches only the host's Datadog agent. OTLP sent to the cluster's ingest would keep `host.name` and `deployment.environment` on `target_info`, not on the series, so the labels a rule needs depend on how the host sends them (its Alloy's `host` and `deployment_environment` external labels, as for the fleet dashboard, would do). Port it with that change.";
    })
    (monitor {
      monitor = "firecracker-host-memory";
      name = "[PROD] Firecracker host memory above high watermark";
      # agent-harness-service reports these per host (hosted_runtimes), not
      # the host agent: Mimir has them from local stacks.
      service = "agent-harness-service";
      inputs = [
        {
          id = "pressure";
          query = q.prometheus ''avg_over_time((max by (host) (computer_host_memory_used_ratio{deployment_environment="prod"}) / min by (host) (computer_host_memory_high_watermark_ratio{deployment_environment="prod"}))[5m:1m])'';
        }
      ];
      window = 300;
      comparator = ">";
      critical = 1;
      noData = "KeepLast";
      translation = "Used over high-watermark memory per host, averaged over 5 minutes at one-minute steps, from the gauges agent-harness-service reports per host (`host` is the gauges' own attribute). ${appMetrics}";
    })
    (monitor {
      monitor = "firecracker-host-unhealthy";
      name = "[PROD] Firecracker host agent unhealthy";
      status = "not-ported";
      reason = "Reads the host agent's `firecracker_host.ready` gauge, which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels. Datadog's query is the per-host minimum's maximum over 2 minutes, below 1, with a 5-minute no-data alert per host.";
    })
    (hostAgent "firecracker-golden-failures" "[PROD] Firecracker golden publication failed"
      "`firecracker_host.golden.builds` counter (`outcome:failed`)"
    )
    (hostAgent "firecracker-reconcile-drift" "[PROD] Firecracker reconcile drift persists"
      "`firecracker_host.reconcile.drift` gauge"
    )
    (monitor {
      monitor = "firecracker-restore-latency";
      name = "[PROD] Firecracker restore p95 slow";
      route = "notify";
      inputs = [
        {
          id = "seconds";
          # Each minute's p95 per host and source, averaged over the minutes
          # of the last 10 that had a restore.
          query = q.prometheus ''avg_over_time(histogram_quantile(0.95, sum by (host, source) (sum_over_time(macro_firecracker_restore_duration_seconds{deployment_environment="prod"}[1m])))[10m:1m])'';
        }
      ];
      window = 600;
      comparator = ">";
      critical = 2;
      warning = 1;
      noData = "KeepLast";
      translation = "Restores from a golden image or a hibernation snapshot that succeeded, per host and source: each minute's p95 duration in seconds (Datadog divides its nanoseconds by 1e9), averaged over the minutes of the last 10 that had one. The derived metric reads the host agent's `firecracker_host.launch` spans, which reach the cluster's traces only once the host sends them there; no data until then. A p95 here is within a histogram bucket, Datadog's within 1%.";
    })
  ]
  ++
    map
      (
        operation:
        hostAgent "firecracker-${operation}-failures" "[PROD] Firecracker ${operation} failures"
          "`firecracker_host.operation.failures` counter (`operation:${operation}`)"
      )
      [
        "create"
        "hibernate"
        "wake"
      ];
}
