{ lib, l }:
let
  dss = ''deployment_environment="$env", job=~"cloud-storage-service|document_storage_service"'';
  pool = "db_client_connection";
  wait = "${pool}_wait_time_seconds";
  rustMetrics = {
    data = "local";
    fidelity = "approx";
    note = "From DSS's pool instruments, which only local runs send to Grafana: prod's go to the Datadog agent alone (crates/platform/macro_entrypoint exports metrics to one endpoint). No availability zone: it is a resource attribute Mimir keeps in target_info only.";
  };
  searchSpans = ''{resource.service.name="cloud-storage-service" && resource.deployment.environment="$env"'';
  tempo = {
    data = "dev";
    fidelity = "approx";
    note = "TraceQL metrics over stored (sampled) traces for Datadog's indexed spans; at most 3 hours, so a fixed 2-hour window.";
  };
  rds =
    metric: statistic:
    l.cloudwatch {
      namespace = "AWS/RDS";
      inherit metric statistic;
      dimensions.DBInstanceIdentifier = "$db";
      period = "60";
      label = "\${PROP('Dim.DBInstanceIdentifier')} ${metric}";
    };
  instance = title: unit: targets: {
    inherit title unit targets;
    status = {
      data = "prod";
      fidelity = "same";
      note = "Same CloudWatch metric for the chosen instances.";
    };
  };
in
{
  uid = "storage-pool-saturation";
  title = "Search and database saturation";
  source = "monitors/storage-pool.ts";
  description = "Whether cloud-storage-service's database pools, its tasks or the database itself are what makes search slow: pool waits and use, slow-acquire warnings, task CPU, search stage latency, and the RDS instance.";
  variables = [
    (l.customVariable "env" "Environment" [
      "prod"
      "dev"
      "local"
    ])
    {
      name = "db";
      label = "Database";
      type = "custom";
      query = "macro-db-prod-read-replica,macro-db-prod,macro-db-dev-read-replica,macro-db-dev";
      multi = true;
      includeAll = false;
      current = {
        text = [ "macro-db-prod-read-replica" ];
        value = [ "macro-db-prod-read-replica" ];
      };
      options = [ ];
    }
  ];
  links = [
    (l.dashboard "MacroDB alerts" "macrodb-alerts")
    (l.traces "Slow searches" ''${searchSpans} && name="perform_unified_search" && duration > 2s}'')
  ];
  rows = [
    {
      title = "Pool";
      panels = [
        {
          title = "cloud-storage-service database pool waits long";
          description = "The longest wait for a connection, per pool (99th percentile of the step's waits): the monitor fires above 5 s, warns above 0.5 s.";
          unit = "s";
          targets = [
            (l.prom "{{db_client_connection_pool_name}}" "histogram_quantile(0.99, sum by (le, db_client_connection_pool_name) (rate(${wait}_bucket{${dss}}[$__rate_interval])))")
          ];
          thresholds = {
            critical = 5;
            warning = 0.5;
          };
          status = rustMetrics;
        }
        {
          title = "Longest wait for a connection (s) by pool and zone";
          datadog = "Longest wait for a connection (s) by pool and zone";
          unit = "s";
          targets = [
            (l.prom "{{db_client_connection_pool_name}} max" "histogram_quantile(1, sum by (le, db_client_connection_pool_name) (rate(${wait}_bucket{${dss}}[$__rate_interval])))")
          ];
          status = rustMetrics;
        }
        {
          title = "Most connections in use in any second, by pool and zone, against the pool maximum";
          targets = [
            (l.prom "{{db_client_connection_pool_name}} in use" "histogram_quantile(1, sum by (le, db_client_connection_pool_name) (rate(${pool}_used_bucket{${dss}}[$__rate_interval])))")
            (l.prom "{{db_client_connection_pool_name}} max" "max by (db_client_connection_pool_name) (${pool}_max{${dss}})")
          ];
          status = rustMetrics;
        }
        {
          title = "Fewest idle connections (one reading a minute), by pool and zone";
          targets = [
            (l.prom "{{db_client_connection_pool_name}}" ''min by (db_client_connection_pool_name) (min_over_time(${pool}_count{${dss}, db_client_connection_state="idle"}[$__rate_interval]))'')
          ];
          status = rustMetrics;
        }
        {
          title = "Probes that timed out or failed, by pool and outcome";
          kind = "bars";
          targets = [
            (l.prom "{{db_client_connection_pool_name}} {{outcome}}" ''sum by (db_client_connection_pool_name, outcome) (increase(${wait}_count{${dss}, outcome!="acquired"}[$__rate_interval]))'')
          ];
          status = rustMetrics;
        }
        {
          title = "Waits over 2 s (sqlx slow-acquire warnings) by service";
          kind = "bars";
          description = "sqlx's `time to acquire exceeded slow threshold` warnings, per service. Click for the lines.";
          targets = [
            (l.loki "{{service_name}}" ''sum by (service_name) (count_over_time({deployment_environment="$env", service_name=~".+"} |= "time to acquire exceeded slow threshold" [$__interval]))'')
          ];
          interval = "5m";
          dataLinks = [
            (l.logs "This service's slow acquires" ''{service_name="''${__field.labels.service_name}", deployment_environment="$env"} |= "time to acquire exceeded slow threshold"'')
          ];
          status = {
            data = "dev";
            fidelity = "same";
            note = "Same log line counted in Loki.";
          };
        }
        {
          title = "cloud-storage-service task CPU (%), average and busiest task";
          unit = "percent";
          targets =
            map
              (
                statistic:
                l.cloudwatchMath {
                  expression = ''SEARCH('{AWS/ECS,ClusterName,ServiceName} MetricName="CPUUtilization" ClusterName="cloud-storage-cluster-$env" ServiceName=cloud-storage-service', '${statistic}', 60)'';
                  label = if statistic == "Average" then "average" else "busiest task";
                  period = "60";
                }
              )
              [
                "Average"
                "Maximum"
              ];
          w = 24;
          status = {
            data = "prod";
            fidelity = "same";
            note = "CloudWatch's ECS service CPU, as Datadog's integration reads it.";
          };
        }
      ];
    }
    {
      title = "Search";
      panels = [
        {
          title = "POST /dss/search p50 and p95 (s)";
          unit = "s";
          targets = [
            (l.traceqlMetrics ''${searchSpans} && kind=server && span.http.request.method="POST" && span.http.route=~".*/search"} | quantile_over_time(duration, .5, .95)'')
          ];
          timeFrom = "2h";
          links = [
            (l.traces "Slow searches" ''${searchSpans} && kind=server && span.http.route=~".*/search" && duration > 2s}'')
          ];
          status = tempo;
        }
        {
          title = "Search stages p95 (ms), indexed spans";
          unit = "s";
          targets = [
            (l.traceqlMetrics ''${searchSpans} && name=~"perform_unified_search|search_unified|enrich_search_response|enrich_documents|enrich_emails|soup.pool.acquire"} | quantile_over_time(duration, .95) by (name)'')
          ];
          timeFrom = "2h";
          status = tempo;
        }
        {
          title = "Unified search p95 (ms) by mode, indexed spans";
          unit = "s";
          targets = [
            (l.traceqlMetrics ''${searchSpans} && name="perform_unified_search"} | quantile_over_time(duration, .95) by (span.search.search_on)'')
          ];
          timeFrom = "2h";
          w = 12;
          status = tempo;
        }
        {
          title = "Unified search p95 (ms) by caller, indexed spans";
          unit = "s";
          targets = [
            (l.traceqlMetrics ''${searchSpans} && name="perform_unified_search"} | quantile_over_time(duration, .95) by (span.search.caller)'')
          ];
          timeFrom = "2h";
          w = 12;
          status = tempo;
        }
      ];
    }
    {
      title = "Database instance";
      panels = [
        (instance "Active sessions per vCPU" "short" [ (rds "DBLoadRelativeToNumVCPUs" "Average") ])
        (instance "Replica lag (s)" "s" [ (rds "ReplicaLag" "Maximum") ])
        (instance "Connections" "short" [ (rds "DatabaseConnections" "Maximum") ])
        (instance "Freeable memory and swap (bytes)" "bytes" [
          (rds "FreeableMemory" "Average")
          (rds "SwapUsage" "Maximum")
        ])
        (instance "Instance I/O credits (EBSIOBalance%) and throughput credits (EBSByteBalance%)" "percent"
          [
            (rds "EBSIOBalance%" "Minimum")
            (rds "EBSByteBalance%" "Minimum")
          ]
        )
        {
          title = "Read plus write IOPS against the prod provisioned storage IOPS";
          description = "Read and write IOPS added, per chosen instance; the dashed line is the 12,000 IOPS prod's storage is provisioned for.";
          unit = "iops";
          targets =
            map
              (
                { metric, refId }:
                l.cloudwatch {
                  namespace = "AWS/RDS";
                  inherit metric refId;
                  statistic = "Average";
                  dimensions.DBInstanceIdentifier = "$db";
                  period = "60";
                  label = "\${PROP('Dim.DBInstanceIdentifier')}";
                  hide = true;
                }
              )
              [
                {
                  metric = "ReadIOPS";
                  refId = "R";
                }
                {
                  metric = "WriteIOPS";
                  refId = "W";
                }
              ]
            ++ [ (l.math "IOPS" "$R + $W") ];
          reference = {
            value = 12000;
            label = "provisioned storage IOPS";
          };
          extra.fieldConfig.defaults.displayName = "\${__field.labels.Series}";
          status = {
            data = "prod";
            fidelity = "same";
            note = "Read plus write per instance, with Datadog's 12,000 IOPS marker.";
          };
        }
        (instance "Disk queue depth" "short" [ (rds "DiskQueueDepth" "Average") ])
        (instance "Disk read latency (s)" "s" [ (rds "ReadLatency" "Average") ])
        (instance "CPU (%) and CPU credit balance (burstable classes only)" "percent" [
          (rds "CPUUtilization" "Average")
          (rds "CPUCreditBalance" "Minimum")
        ])
      ];
    }
  ];
}
