{ lib, l }:
let
  env = ''deployment_environment="$env"'';
  calls =
    kind: extra:
    l.spanCalls "5m" "service"
      ''${env}, span_kind="SPAN_KIND_${kind}", status_code="STATUS_CODE_ERROR"${extra}'';
  errorTraces =
    kind:
    l.traces "This service's ${lib.toLower kind} errors" ''{resource.service.name="''${__field.labels.service}" && resource.deployment.environment="$env" && kind=${lib.toLower kind} && status=error}'';
  spans = {
    data = "dev";
    fidelity = "approx";
    note = "Span metrics over every span (sampler) for Datadog's APM stats; anomaly as standard deviations from the last day, not Datadog's seasonal 'agile' model.";
  };
  # The signal and how unusual it is, side by side.
  pair = title: unit: legend: expr: links: [
    {
      inherit title unit;
      description = "Per service, per 5 minutes.";
      targets = [ (l.prom legend expr) ];
      interval = "5m";
      w = 12;
      legend = "table";
      dataLinks = links;
      status = spans;
    }
    {
      title = "${title}: how unusual";
      description = "Standard deviations from each service's own last day, at 5-minute steps. Datadog's anomaly monitor fires outside its band of 3; a line above 3 is that.";
      targets = [ (l.prom legend (l.zScore expr)) ];
      interval = "5m";
      thresholds.critical = 3;
      w = 12;
      legend = "table";
      dataLinks = links;
      # Datadog's panel and its band are one; this is the band's half.
      status = spans // {
        fidelity = "new";
        note = "The anomaly half of the Datadog panel beside it.";
      };
    }
  ];
in
{
  uid = "regression-alerts";
  title = "Regression alerts";
  source = "monitors/regressions.ts";
  description = "Errors and latency per service against their own recent past: server, internal and queue-consumer span errors, error logs, and p95 latency of the busiest APIs. From every span and log line, before sampling. Click a series for its error traces or logs.";
  variables = [ (l.envVariable "traces_spanmetrics_calls_total") ];
  links = [
    (l.traces "Error traces" ''{resource.deployment.environment="$env" && status=error}'')
    (l.dashboard "Macro dev telemetry" "macro-dev-telemetry")
  ];
  rows = [
    {
      title = "Errors";
      panels =
        pair "HTTP server errors" "short" "{{service}}" (calls "SERVER" "") [ (errorTraces "SERVER") ]
        ++ pair "Internal span errors" "short" "{{service}}" (calls "INTERNAL" '', service!="web-app"'') [
          (errorTraces "INTERNAL")
        ]
        ++ pair "Queue consumer errors" "short" "{{service}}" (calls "CONSUMER" "") [
          (errorTraces "CONSUMER")
        ]
        ++
          map
            (
              panel:
              panel
              // {
                status =
                  panel.status
                  // {
                    data = "dev";
                  }
                  // lib.optionalAttrs (panel.status.fidelity != "new") {
                    note = "Same derived error-log count; anomaly as standard deviations from the last day.";
                  };
              }
            )
            (
              pair "Error logs" "short" "{{service}}" (l.deltaSum "5m" "service" "macro_logs_errors" env) [
                (l.logs "This service's error logs" ''{service_name="''${__field.labels.service}", deployment_environment="$env"} | detected_level="error"'')
              ]
            );
    }
    {
      title = "Latency";
      panels =
        pair "HTTP latency p95" "s" "{{service}}"
          (l.spanQuantile "0.95" "5m" "service"
            ''${env}, span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"''
          )
          [
            (l.traces "This service's slow requests" ''{resource.service.name="''${__field.labels.service}" && resource.deployment.environment="$env" && kind=server && duration > 1s}'')
          ];
    }
  ];
}
