# infra/stacks/monitoring/monitors/rds.ts
{ lib, q, ... }:
let
  # Allocated storage in GiB (`aws rds describe-db-instances`), for Datadog's
  # `aws.rds.total_storage_space`, which comes from the RDS API: CloudWatch
  # has no such metric. Only instances without storage autoscaling: MacroDB
  # (prod, dev and their replicas) autoscales, so a size written here went
  # stale on its first resize (5,000 GiB here while prod reached 6,050) and the
  # percentage drifted both ways. Datadog's monitor, which reads the size, and
  # prod-alerts.nix's free-bytes rules (and the forecast in macrodb.nix) cover
  # MacroDB; their uids are in alerting.nix's deleteRules.
  allocated = {
    us-east-1 = {
      fusionauth-db-dev = 20;
      fusionauthdb-prod = 50;
      macro-connect-dev-db = 20;
      macro-connect-prod-db = 20;
    };
    us-east-2.observability-grafana = 20;
  };
  storage = region: instance: gib: {
    monitor = "rds-storage-utilization";
    part = instance;
    datadogId = 6120132;
    route = "page";
    name = "[AWS] RDS Storage utilization is high";
    environment = "prod";
    service = instance;
    inputs = [
      {
        id = "free";
        reducer = "mean";
        query = q.cloudwatch {
          inherit region;
          namespace = "AWS/RDS";
          metricName = "FreeStorageSpace";
          dimensions.DBInstanceIdentifier = [ instance ];
          statistic = "Average";
        };
      }
    ];
    value = "100 - $free / (${toString gib} * 1073741824) * 100";
    window = 3600;
    delay = 900;
    comparator = ">";
    noData = "KeepLast";
    critical = 90;
    warning = 85;
    translation = "Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (${toString gib} GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.";
    comparison = "Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: macro-db-prod and its replica warned from 11-27 00:52 and 00:21 in Datadog and a minute later in Grafana, and were still warning at the end; the other six instances fired in neither. macro-db-dev grew from 50 to 100 GiB in five storage autoscaling steps on 11-26 and 11-27 (Datadog's `aws.rds.total_storage_space`), and Datadog warned for 3 to 5½ hours each time, ending 1 to 1¾ hours after the resize. A fixed size can't follow that: replayed with 100 GiB throughout, Grafana reads the instance fuller than it was, in warning or critical for 52 of the last 58 hours (19 of them critical) against Datadog's 23 in warning. Replayed dividing by Datadog's size at each hour instead, Grafana's five episodes start a minute after Datadog's, and the four that end inside the window end 2 to 4 minutes after; but Grafana reads critical for 38 to 61 minutes around each resize (known only to the hour), while the hour's average still holds free space from before it. macro-db-dev is now at 100 GiB, its autoscaling maximum, so its size here holds; macro-db-prod and both replicas can still grow past theirs. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: from the first evaluation Grafana warned on the same three instances as Datadog; macro-db-dev recovered at 00:02 in Grafana (still dividing by 90 GiB) and 00:09 in Datadog, and at 00:48 both warn on macro-db-prod and its replica.";
  };
  # Datadog's `environment:prod OR database_instance:macro-db-prod…`: the
  # instances it evaluated when this was written, by region.
  prod = {
    us-east-1 = [
      "fusionauthdb-prod"
      "macro-connect-prod-db"
      "macro-db-prod"
      "macro-db-prod-read-replica"
    ];
    us-east-2 = [ "observability-grafana" ];
  };
  instances = region: metricName: id: {
    inherit id;
    reducer = "mean";
    query = q.cloudwatch {
      inherit region metricName;
      namespace = "AWS/RDS";
      dimensions.DBInstanceIdentifier = prod.${region};
      statistic = "Average";
    };
  };
  freeable = region: {
    monitor = "rds-low-freeable-memory";
    part = region;
    datadogId = 16918778;
    route = "notify";
    name = "Low freeable memory for {{database_instance.name}}";
    environment = "prod";
    service = "rds";
    tagLabels.database_instance = "DBInstanceIdentifier";
    inputs = [ (instances region "FreeableMemory" "freeable") ];
    window = 3600;
    delay = 900;
    comparator = "<";
    noData = "KeepLast";
    critical = 250000000;
    warning = 500000000;
    translation = "Per instance, a rule per region, with the thresholds in `monitors/rds.ts` (250 MB, warning 500 MB). Datadog still runs the ones before https://github.com/macro-inc/macro/pull/9608 (2 GB, warning 3 GB), which the small instances are always under.";
    comparison = "Live from 2026-11-30 08:03 UTC, the rule's first hour: observability-grafana critical in both (174 MB free). Datadog is also in Alert for macro-connect-prod-db (1.1 GB free), under its older 2 GB threshold only, and this rule isn't.";
  };
  iops = region: {
    monitor = "rds-high-iops";
    part = region;
    datadogId = 16918920;
    route = "notify";
    name = "Database high iops for {{database_instance.name}}";
    environment = "prod";
    service = "rds";
    tagLabels.database_instance = "DBInstanceIdentifier";
    inputs = [
      (instances region "WriteIOPS" "write")
      (instances region "ReadIOPS" "read")
    ];
    value = "$write + $read";
    window = 3600;
    delay = 900;
    comparator = ">";
    noData = "KeepLast";
    critical = 12000;
    warning = 11000;
    translation = "Read and write IOPS per instance, each averaged over the hour, a rule per region, critical at MacroDB's 12,000 provisioned IOPS. Datadog's `.as_rate()` changes nothing on a per-second gauge.";
    comparison = "Live from 2026-11-30 08:03 UTC, the rule's first hour: macro-db-prod critical (13 thousand IOPS) and its read replica warning (9.4 thousand), as in Datadog (Alert since 06:38, Warn since 07:47).";
  };
  # Every five minutes of the prod instances' connections but macro-db-prod's
  # (Datadog's `name:*-prod,!name:macro-db-prod`), each a series labelled with
  # its instance.
  connections = suffix: {
    expression = "SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName=\"DatabaseConnections\" DBInstanceIdentifier=\"fusionauthdb-prod\"', 'Average', 300)${suffix}";
    label = "\${PROP('Dim.DBInstanceIdentifier')}";
  };
in
{
  source = "monitors/rds.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "rds-proxy-connections";
      datadogId = 1076524;
      route = "page";
      name = "[PROD] Excessive concurrent connections in rds proxy";
      environment = "prod";
      service = "macrodb-proxy-prod";
      inputs = [
        {
          id = "connections";
          reducer = "mean";
          query = q.cloudwatchMath {
            # Over the series that reported: AVG counts a gap as 0.
            expression = "SUM(SEARCH('Namespace=\"AWS/RDS\" MetricName=\"DatabaseConnections\" ProxyName=\"macrodb-proxy-prod\" TargetGroup=\"default\"', 'Sum', 60)) / DATAPOINT_COUNT(SEARCH('Namespace=\"AWS/RDS\" MetricName=\"DatabaseConnections\" ProxyName=\"macrodb-proxy-prod\" TargetGroup=\"default\"', 'Sum', 60))";
          };
        }
      ];
      window = 3600;
      delay = 900;
      comparator = ">";
      critical = 500;
      translation = "Datadog's `aws.rds.proxy.database_connections` is CloudWatch's per-minute Sum (not Average) of each of the proxy's target series (read-write role, read-only role, target), averaged across the ones that reported each minute (CloudWatch's `AVG` would count a gap as 0): about 54 when Datadog showed 54.08.";
      comparison = "Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: fired in neither. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: Grafana's rule errored on every evaluation until its metric math query got a statistic (Grafana refuses a CloudWatch query without one). Since that reached Grafana at 2026-11-28 00:04, state history records no Error or NoData state for it, and neither system has fired.";
    }
    {
      monitor = "rds-high-cpu";
      datadogId = 1062630;
      route = "page";
      name = "[PROD] RDS High CPU Utilization";
      environment = "prod";
      service = "rds";
      inputs = [
        {
          id = "cpu";
          reducer = "mean";
          query = q.cloudwatch {
            namespace = "AWS/RDS";
            metricName = "CPUUtilization";
            dimensions.DBInstanceIdentifier = [
              "fusionauthdb-prod"
              "macro-db-prod"
            ];
            statistic = "Average";
          };
        }
      ];
      window = 3600;
      delay = 900;
      comparator = ">=";
      critical = 95;
      warning = 80;
      translation = "Datadog's `name:*-prod` as the instances it matches today, fusionauthdb-prod and macro-db-prod; an instance added later needs adding here.";
      comparison = "Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: fired in neither, on either instance. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.";
    }
    {
      monitor = "rds-connection-anomaly";
      datadogId = 6120237;
      route = "notify";
      name = "[AWS] RDS Anomaly in database connections";
      environment = "prod";
      service = "rds";
      interval = "5m";
      inputs = [
        {
          id = "recent";
          reducer = "min";
          query = q.cloudwatchMath (connections "");
        }
        {
          id = "mean";
          reducer = "mean";
          window = 86400;
          endsBefore = 3600;
          query = q.cloudwatchMath (connections "");
        }
        {
          id = "square";
          reducer = "mean";
          window = 86400;
          endsBefore = 3600;
          query = q.cloudwatchMath (connections "^2");
        }
        {
          # Datadog's 15-minute recovery window.
          id = "peak";
          reducer = "max";
          window = 900;
          query = q.cloudwatchMath (connections "");
        }
      ];
      # How many standard deviations of the day before the last hour the
      # hour's lowest point is above that day's mean (+1 keeps a flat day
      # finite).
      value = "($recent - $mean) / (($square - $mean * $mean + 1) ** 0.5)";
      # The same for the last 15 minutes' highest point: the rule resolves
      # once no point of those 15 minutes is outside the band.
      recovery = "($peak - $mean) / (($square - $mean * $mean + 1) ** 0.5)";
      window = 3600;
      delay = 900;
      comparator = ">=";
      critical = 2;
      noData = "KeepLast";
      translation = "Datadog's `anomalies(…, 'basic', 2)` with 99% of its one-hour alert window above the band, as a band of 2 standard deviations around the mean of the day before the hour, which every five-minute point of the hour that has data must clear (Datadog's `requireFullWindow` is off too). Once firing, it resolves when no point of the last 15 minutes is outside the band, Datadog's 15-minute recovery window. `name:*-prod,!name:macro-db-prod` is fusionauthdb-prod; an instance added later needs adding here. Datadog's basic model follows a rolling window rather than a fixed day, so the two disagree near the band's edge.";
    }
    {
      monitor = "macrodb-low-burst-balance";
      datadogId = 1062636;
      route = "notify";
      name = "[PROD] MacroDB Low Burst Balance";
      status = "not-ported";
      reason = "macro-db-prod has no `BurstBalance` in CloudWatch (its storage type has no burst credits), so Datadog's monitor is in No Data and a rule would never have a value. `macrodb-io-credits` (`EBSIOBalance%`) covers the instance's I/O credits.";
    }
  ]
  ++ map freeable [
    "us-east-1"
    "us-east-2"
  ]
  ++ map iops [
    "us-east-1"
    "us-east-2"
  ]
  ++ lib.concatLists (
    lib.mapAttrsToList (region: instances: lib.mapAttrsToList (storage region) instances) allocated
  );
}
