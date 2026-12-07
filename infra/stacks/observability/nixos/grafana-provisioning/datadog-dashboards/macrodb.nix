{ lib, l }:
let
  a = l.prodAlerts;
  both = [
    "macro-db-prod"
    "macro-db-prod-read-replica"
  ];
  rds =
    metric: statistic: extra:
    l.cloudwatch (
      {
        namespace = "AWS/RDS";
        inherit metric statistic;
        dimensions.DBInstanceIdentifier = both;
        period = "60";
        label = "\${PROP('Dim.DBInstanceIdentifier')}";
      }
      // extra
    );
  label = "\${PROP('Dim.DBInstanceIdentifier')}";
  searchText =
    metric: statistic: period:
    ''SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="${metric}" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="macro-db-prod-read-replica")', '${statistic}', ${toString period})'';
  search =
    metric: statistic: period: extra:
    l.cloudwatchMath (
      {
        expression = searchText metric statistic period;
        inherit label;
        period = toString period;
      }
      // extra
    );
  pg = ''datname="macrodb"'';
  slowQueries = l.dashboard "PostgreSQL queries" "macro-postgres-queries";
  devCollector = {
    data = "dev";
    fidelity = "approx";
    note = "Datadog reads Database Monitoring on macro-db-prod; Grafana's Postgres collector reads only the dev databases, so this shows macro-db-dev until a collector runs against prod.";
  };
in
{
  uid = "macrodb-alerts";
  title = "MacroDB alerts";
  source = "monitors/macrodb.ts";
  description = "macro-db-prod and its read replica against each monitor's band: memory, load, I/O credits, connections, replication, locks and storage. The CloudWatch panels read the query Grafana's paging rules evaluate.";
  from = "now-24h";
  links = [
    (l.dashboard "Prod alerts" "prod-alerts")
    slowQueries
    (l.dashboard "PostgreSQL (dev)" "macro-postgres")
  ];
  rows = [
    {
      title = "Memory";
      panels = [
        (l.prodAlert a.macrodb-primary-freeable-memory { })
        (l.prodAlert a.macrodb-replica-freeable-memory { })
        (l.prodAlert a.macrodb-swap { })
      ];
    }
    {
      title = "Load";
      panels = [
        (l.prodAlert a.macrodb-load { })
        (l.prodAlert a.macrodb-cpu { })
        (l.prodAlert a.macrodb-primary-cpu-saturated { })
        (l.prodAlert a.macrodb-read-latency { })
      ];
    }
    {
      title = "Instance I/O credits";
      panels = [
        (l.prodAlert a.macrodb-io-credits { w = 6; })
        {
          title = "Read plus write IOPS against the provisioned storage IOPS";
          description = "Read and write IOPS together, per instance.";
          unit = "iops";
          targets = [
            (search "ReadIOPS" "Average" 60 {
              refId = "R";
              hide = true;
            })
            (search "WriteIOPS" "Average" 60 {
              refId = "W";
              hide = true;
            })
            (l.math "IOPS" "$R + $W")
          ];
          reference = {
            value = 12000;
            label = "provisioned storage IOPS";
          };
          extra.fieldConfig.defaults.displayName = "\${__field.labels.Series}";
          w = 6;
          status = {
            data = "prod";
            fidelity = "same";
            note = "Metric math over the same two metrics, with Datadog's 12,000 IOPS marker.";
          };
        }
        {
          title = "Disk queue depth";
          targets = [ (rds "DiskQueueDepth" "Average" { }) ];
          w = 6;
          status = {
            data = "prod";
            fidelity = "same";
            note = "";
          };
        }
        {
          title = "Instance throughput credits (EBSByteBalance%)";
          unit = "percent";
          targets = [ (rds "EBSByteBalance%" "Minimum" { }) ];
          w = 6;
          status = {
            data = "prod";
            fidelity = "same";
            note = "";
          };
        }
      ];
    }
    {
      title = "Connections and replication";
      panels = [
        (l.prodAlert a.macrodb-primary-connections { })
        (l.prodAlert a.macrodb-replica-connections { })
        (l.prodAlert a.macrodb-replica-lag { })
      ];
    }
    {
      title = "Locks";
      panels = [
        {
          title = "macro-db-prod connections blocked on locks";
          description = "Backends waiting on a lock, per instance, from the Postgres collector. Datadog's monitor: critical above 50, warning above 20.";
          targets = [
            (l.prom "{{db_instance}}" ''sum by (db_instance) (pg_stat_activity_count{${pg},wait_event_type="Lock"})'')
          ];
          thresholds = {
            critical = 50;
            warning = 20;
          };
          w = 8;
          links = [ slowQueries ];
          status = devCollector;
        }
        {
          title = "macro-db-prod long-running transaction";
          description = "The oldest open transaction per instance, as its smallest reading over 5 minutes (Datadog's `moving_rollup(..., 300, 'min')`), so one long statement doesn't fire it.";
          unit = "s";
          targets = [
            (l.prom "{{db_instance}}" "min_over_time(max by (db_instance) (pg_stat_activity_max_tx_duration{${pg}})[5m:1m])")
          ];
          thresholds = {
            critical = 1500;
            warning = 300;
          };
          w = 8;
          links = [ slowQueries ];
          status = devCollector;
        }
        {
          title = "Sessions by state and wait";
          description = "Not in Datadog's dashboard: what the connections are doing.";
          targets = [
            (l.prom "{{db_instance}} {{state}} {{wait_event_type}}" "sum by (db_instance, state, wait_event_type) (pg_stat_activity_count{${pg}}) > 0")
          ];
          w = 8;
          status = devCollector // {
            fidelity = "new";
          };
        }
      ];
    }
    {
      title = "Storage";
      panels = [
        # Datadog's storage forecast graph has no panel here: it forecasts used
        # bytes against the autoscaling cap, and CloudWatch has no allocated
        # storage to subtract free space from.
        (l.prodAlert a.macrodb-free-storage { w = 24; })
      ];
    }
    (l.alertRules ''{service="macro-db-prod"}'')
  ];
}
