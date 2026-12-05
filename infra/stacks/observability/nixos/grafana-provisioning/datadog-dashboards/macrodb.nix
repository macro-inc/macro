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
        (l.prodAlert a.macrodb-free-storage { w = 12; })
        {
          title = "macro-db-prod free storage forecast to run low within a week";
          description = "Days until free storage falls to 500 GB at each 6 hours' rate of change. Datadog's monitor fires when a linear forecast a week out is below 500 GB; here, below 7 days. A line off the top (60 days) is storage not shrinking; 0 is storage already below 500 GB.";
          unit = "d";
          targets = [
            (search "FreeStorageSpace" "Minimum" 21600 {
              refId = "F";
              hide = true;
            })
            (l.cloudwatchMath {
              expression = "RATE(${searchText "FreeStorageSpace" "Minimum" 21600})";
              inherit label;
              period = "21600";
              refId = "R";
              hide = true;
            })
            (l.math "days" "($F > 500000000000) * (($R < 0) * ($F - 500000000000) / ((abs($R) + 1e-12) * 86400) + ($R >= 0) * 999)")
          ];
          thresholds = {
            critical = 7;
            below = true;
          };
          min = 0;
          extra.fieldConfig.defaults = {
            max = 60;
            displayName = "\${__field.labels.Series}";
          };
          timeFrom = "now-7d";
          w = 12;
          status = {
            data = "prod";
            fidelity = "approx";
            note = "Days left at a 6-hour rate of change, for Datadog's linear forecast.";
          };
        }
      ];
    }
    (l.alertRules ''{service="macro-db-prod"}'')
  ];
}
