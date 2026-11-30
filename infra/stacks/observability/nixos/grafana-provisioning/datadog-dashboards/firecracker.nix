{ lib, l }:
let
  sel = extra: ''deployment_environment="$env", job="firecracker-host"${extra}'';
  failures = "firecracker_host_operation_failures_total";
  golden = "firecracker_host_golden_builds_total";
  hostAgent = {
    data = "none";
    fidelity = "same";
    note = "Name predicted from the instrument: the host agent sends OpenTelemetry to the Datadog agent on each Firecracker host (nix/hosts/_nixos/firecracker-host.nix `otlpEndpoint`), so Grafana has no series yet. The host's Alloy already ships its system and cgroup metrics (the fleet dashboards).";
  };
  lifecycle = title: operation: extra: {
    inherit title;
    kind = "bars";
    description = "Failed `${operation}` operations per host and step.";
    targets = [
      (l.prom "{{host_name}}" (
        l.increaseSum "$__rate_interval" "host_name" failures (sel '', operation="${operation}"${extra}'')
      ))
    ];
    thresholds = {
      critical = 3;
      warning = 1;
    };
    links = [
      (l.traces "Failed ${operation} spans" ''{resource.service.name="firecracker-host" && resource.deployment.environment="$env" && name=~".*${operation}.*" && status=error}'')
    ];
    status = hostAgent;
  };
in
{
  uid = "firecracker-computers";
  title = "Firecracker computer alerts";
  source = "monitors/firecracker.ts";
  description = "Firecracker computers: restore latency, create, hibernate and wake failures, host agent health and memory, reconcile drift, and golden image publication.";
  variables = [
    (l.customVariable "env" "Environment" [
      "prod"
      "dev"
    ])
  ];
  links = [
    (l.dashboard "Macro computers fleet" "macro-computers-fleet")
    (l.dashboard "Firecracker hosts: capacity" "macro-firecracker-capacity")
    (l.traces "Host agent errors" ''{resource.service.name="firecracker-host" && resource.deployment.environment="$env" && status=error}'')
  ];
  rows = [
    {
      title = "Lifecycle";
      panels = [
        {
          title = "Firecracker restore p95 slow";
          unit = "s";
          description = "Restore time p95 per host and source, from every restore span (derived metric).";
          targets = [
            (l.prom "{{host}} {{source}}" (
              l.deltaQuantile "0.95" "$__interval" "host, source" "macro_firecracker_restore_duration_seconds"
                ''deployment_environment="$env"''
            ))
          ];
          interval = "5m";
          thresholds = {
            critical = 2;
            warning = 1;
          };
          w = 6;
          links = [
            (l.traces "Slow restores" ''{resource.service.name="firecracker-host" && resource.deployment.environment="$env" && name="firecracker_host.launch" && (span.source="golden" || span.source="hibernation") && duration > 1s}'')
          ];
          status = {
            data = "none";
            fidelity = "same";
            note = "Same derived distribution; no Firecracker restore spans reach Grafana yet (the host agent's spans go to the Datadog agent).";
          };
        }
        (
          lifecycle "Firecracker create failures" "create" '', error_code!="golden_not_ready"'' // { w = 6; }
        )
        (lifecycle "Firecracker hibernate failures" "hibernate" "" // { w = 6; })
        (lifecycle "Firecracker wake failures" "wake" "" // { w = 6; })
      ];
    }
    {
      title = "Host health";
      panels = [
        {
          title = "Firecracker host agent unhealthy";
          description = "1 when the host agent reports ready. The monitor fires when a host reports not ready (below 1).";
          targets = [
            (l.prom "{{host_name}}" ''min by (host_name) ({__name__=~"firecracker_host_ready(_ratio)?", ${sel ""}})'')
          ];
          thresholds = {
            critical = 1;
            below = true;
          };
          status = hostAgent;
        }
        {
          title = "Firecracker host memory above high watermark";
          description = "Memory used against the host's high watermark: above 1 is past it.";
          targets = [
            (l.prom "{{host_name}}" ''max by (host_name) ({__name__=~"computer_host_memory_used_ratio(_ratio)?", deployment_environment="$env"}) / min by (host_name) ({__name__=~"computer_host_memory_high_watermark_ratio(_ratio)?", deployment_environment="$env"})'')
          ];
          thresholds.critical = 1;
          status = hostAgent;
        }
        {
          title = "Firecracker reconcile drift persists";
          targets = [
            (l.prom "{{host_name}}" "max by (host_name) (firecracker_host_reconcile_drift{${sel ""}})")
          ];
          thresholds.critical = 0;
          status = hostAgent;
        }
      ];
    }
    {
      title = "Golden publication";
      panels = [
        {
          title = "Firecracker golden publication failed";
          kind = "bars";
          targets = [
            (l.prom "{{host_name}}" (
              l.increaseSum "$__rate_interval" "host_name" golden (sel '', outcome="failed"'')
            ))
          ];
          thresholds.critical = 1;
          w = 12;
          status = hostAgent;
        }
        {
          title = "Firecracker golden secret scan refused";
          kind = "bars";
          targets = [
            (l.prom "{{host_name}}" (
              l.increaseSum "$__rate_interval" "host_name" golden (sel '', outcome="secret_refused"'')
            ))
          ];
          thresholds.critical = 1;
          w = 12;
          status = hostAgent;
        }
      ];
    }
    (l.alertRules ''{datadog_monitor=~"firecracker-.*"}'')
  ];
}
