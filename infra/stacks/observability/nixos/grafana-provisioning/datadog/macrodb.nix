# infra/stacks/monitoring/monitors/macrodb.ts
{ q, linearForecast, ... }:
let
  prodAlerts = "The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query:";
  inGrafana =
    {
      monitor,
      datadogId,
      name,
      pages ? true,
      reason,
    }:
    {
      inherit monitor datadogId name;
      route = "notify";
      status = "in-grafana";
      grafanaRules = [
        "${monitor}-crit"
        "${monitor}-warn"
      ];
      reason = "${prodAlerts} ${reason} ${
        if pages then
          "Grafana pages on critical; Datadog's copy only notifies."
        else
          "It notifies, as Datadog's does."
      }";
    };
in
{
  source = "monitors/macrodb.ts";
  interval = "1m";
  monitors = [
    (
      linearForecast {
        expression = "SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName=\"FreeStorageSpace\" (DBInstanceIdentifier=\"macro-db-prod\" OR DBInstanceIdentifier=\"macro-db-prod-read-replica\")', 'Average', 3600)";
        label = "\${PROP('Dim.DBInstanceIdentifier')}";
        hours = 168;
        toward = "down";
      }
      // {
        monitor = "macrodb-free-storage-forecast";
        datadogId = 23404619;
        route = "notify";
        name = "[PROD] macro-db-prod free storage forecast to run low within a week";
        environment = "prod";
        service = "macro-db-prod";
        interval = "5m";
        comparator = "<=";
        critical = 500000000000;
        translation = "Datadog's linear forecast of each instance's hourly mean (its `min:` is across an instance's series, of which there is one, and its forecast rolls each hour up by the mean), a line fitted to the last week, at its lowest in the next week less one deviation, the low edge of Datadog's band. `macro-db-prod*` is the primary and its replica. The band is one standard deviation of the week's points around the line; Datadog doesn't document how it sizes its band, and its `model='default'` may also refit after a level shift, where this is a plain least-squares fit.";
        comparison = "Live from 2026-11-30 08:06 UTC, its first evaluations: both instances critical (the band's low edge within the week: 37 GB for macro-db-prod, 118 GB for its replica), as in Datadog, which has been in Alert on both since 11-27 07:16 UTC.";
      }
    )
    (inGrafana {
      monitor = "macrodb-primary-freeable-memory";
      datadogId = 23404625;
      name = "[PROD] macro-db-prod freeable memory low";
      reason = "macro-db-prod's `FreeableMemory` Average, averaged over 15 minutes, warning below 2 GB and critical below 1 GB.";
    })
    (inGrafana {
      monitor = "macrodb-replica-freeable-memory";
      datadogId = 23404615;
      name = "[PROD] macro-db-prod-read-replica freeable memory low";
      reason = "The replica's `FreeableMemory` Average, averaged over 15 minutes, warning below 1.5 GB and critical below 750 MB.";
    })
    (inGrafana {
      monitor = "macrodb-swap";
      datadogId = 23404624;
      name = "[PROD] macro-db-prod swapping";
      reason = "Each instance's `SwapUsage` Maximum, averaged over 15 minutes, warning above 2 GB and critical above 5 GB.";
    })
    (inGrafana {
      monitor = "macrodb-load";
      datadogId = 23404613;
      name = "[PROD] macro-db-prod database load above vCPU count";
      reason = "Each instance's `DBLoadRelativeToNumVCPUs` Average, averaged over 15 minutes, warning above 2 and critical above 4.";
    })
    (inGrafana {
      monitor = "macrodb-cpu";
      datadogId = 23404614;
      name = "[PROD] macro-db-prod CPU high";
      reason = "Each instance's `CPUUtilization` Average, averaged over 15 minutes, warning above 70 and critical above 85%.";
    })
    {
      monitor = "macrodb-primary-cpu-saturated";
      datadogId = null;
      name = "[PROD] macro-db-prod CPU saturated";
      route = "notify";
      status = "in-grafana";
      grafanaRules = [ "macrodb-primary-cpu-saturated-crit" ];
      reason = "${prodAlerts} macro-db-prod's `CPUUtilization` Average, firing when every minute of five is at least 90% and resolving once every minute of five is under 80%. Datadog's copy reads the same minimum 15 minutes late and recovers once that minimum is under 80. It notifies, as Datadog's copy will once the monitoring stack deploys it.";
    }
    (inGrafana {
      monitor = "macrodb-primary-connections";
      datadogId = 23404617;
      name = "[PROD] macro-db-prod connections high";
      reason = "macro-db-prod's `DatabaseConnections` Maximum, averaged over 10 minutes, warning above 1700 and critical above 2200.";
    })
    (inGrafana {
      monitor = "macrodb-replica-connections";
      datadogId = 23404622;
      name = "[PROD] macro-db-prod-read-replica connections high";
      pages = false;
      reason = "The replica's `DatabaseConnections` Maximum, averaged over 10 minutes, warning above 550 and critical above 700.";
    })
    (inGrafana {
      monitor = "macrodb-replica-lag";
      datadogId = 23404620;
      name = "[PROD] macro-db-prod-read-replica lagging";
      reason = "The replica's `ReplicaLag` Maximum, averaged over 10 minutes, warning above 60 and critical above 300 seconds.";
    })
    (inGrafana {
      monitor = "macrodb-read-latency";
      datadogId = 23404618;
      name = "[PROD] macro-db-prod disk read latency high";
      pages = false;
      reason = "Each instance's `ReadLatency` Average, averaged over 15 minutes, warning above 5 ms and critical above 10 ms.";
    })
    (inGrafana {
      monitor = "macrodb-io-credits";
      datadogId = null;
      name = "[PROD] macro-db-prod instance I/O credits draining";
      pages = false;
      reason = "Each instance's `EBSIOBalance%` Minimum, averaged over 15 minutes, warning below 70 and critical below 40%. Datadog has no monitor deployed for it yet.";
    })
    (inGrafana {
      monitor = "macrodb-free-storage";
      datadogId = 23404616;
      name = "[PROD] macro-db-prod free storage low";
      reason = "Each instance's `FreeStorageSpace` Minimum over the hour, warning below 1.5 TB and critical below 1 TB. Grafana takes the hour's lowest minute where Datadog averages the minute minima, so Grafana fires a little sooner.";
    })
    {
      monitor = "macrodb-blocked-connections";
      datadogId = 23404623;
      route = "page";
      name = "[PROD] macro-db-prod connections blocked on locks";
      status = "not-ported";
      reason = "Datadog Database Monitoring's blocked connections have no Grafana source yet. The Postgres collector (`nixos/database-collector/`) reads only the dev databases, and its exporter has no series for backends waiting on a lock (`pg_stat_activity_count` has no wait event). Porting needs a collector on macro-db-prod and its replica with a query counting `wait_event_type = 'Lock'` per instance.";
    }
    {
      monitor = "macrodb-long-transactions";
      datadogId = 23404621;
      route = "notify";
      name = "[PROD] macro-db-prod long-running transaction";
      environment = "prod";
      service = "macro-db-prod";
      tagLabels.host = "db_instance";
      inputs = [
        {
          id = "seconds";
          query = q.prometheus ''min_over_time(max by (db_instance) (pg_stat_activity_max_tx_duration{db_instance=~"macro-db-prod.*"})[5m:1m])'';
        }
      ];
      window = 300;
      comparator = ">";
      critical = 1500;
      warning = 300;
      noData = "KeepLast";
      translation = "The oldest open transaction per instance, in seconds, from the Postgres collector's `pg_stat_activity_max_tx_duration` (`now() - xact_start` over every backend, as Datadog's `xact_start_age`), its lowest one-minute reading in 5 minutes. Datadog's `host:macro-db-prod*` is the primary and its read replica. The collector (`nixos/database-collector/`) reads only the dev databases today, so no data until it reads macro-db-prod and its replica.";
      comparison = "Nothing to compare yet: no prod series. Datadog has no series for dev; on macro-db-dev the same reading passed the 300 s warning twice in the week to 2026-11-30 (480 s at 11-23 22:16 and 858 s at 11-24 02:11 UTC) and never the 1500 s critical.";
    }
  ];
}
