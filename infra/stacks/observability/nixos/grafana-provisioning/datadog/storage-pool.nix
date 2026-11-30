# infra/stacks/monitoring/monitors/storage-pool.ts
{ q, appMetrics, ... }:
let
  # Waits recorded in the last minute, per series: the cumulative reading
  # less the one a minute before, or all of it for a series that is newer
  # or restarted from 0 since (as search-freshness.nix's `counted`, and not
  # `increase()` for the same reason). A series restarted when its count or
  # any of its buckets went down, and then every one of its buckets takes its
  # whole reading, so the buckets stay cumulative. A restart goes unseen only
  # when every bucket is back above its old reading within the minute.
  minute =
    suffix:
    let
      series =
        name:
        ''db_client_connection_wait_time_seconds_${name}{deployment_environment="prod", job="cloud-storage-service"}'';
      step = name: "(${series name} - ${series name} offset 1m)";
    in
    "(((${step suffix} unless ignoring (le) ${step "bucket"} < 0) unless ignoring (le) ${step "count"} < 0) or ${series suffix})";
  pool = "db_client_connection_pool_name";
  # Each minute's longest wait per pool, as the upper bound of its highest
  # bucket; a minute without one is 0, as Datadog's `default_zero`.
  longest = "(histogram_quantile(1, sum by (le, ${pool}) ${minute "bucket"}) >= 0) or (sum by (${pool}) ${minute "count"} * 0)";
in
{
  source = "monitors/storage-pool.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "storage-pool-wait";
      datadogId = null;
      route = "notify";
      name = "[PROD] cloud-storage-service database pool waits long";
      environment = "prod";
      service = "cloud-storage-service";
      tagLabels."db.client.connection.pool.name" = pool;
      inputs = [
        {
          id = "seconds";
          query = q.prometheus "sum_over_time((${longest})[10m:1m]) / 10";
        }
      ];
      window = 600;
      comparator = ">";
      critical = 5;
      warning = 0.5;
      translation = "Each minute's longest wait for a database connection per pool, in seconds, averaged over 10 minutes with a minute without a wait as 0. The histogram has buckets, not Datadog's exact maximum, so a minute's longest wait reads as the top of its bucket (0.6 s reads as 1 s): both thresholds are bucket bounds, so a minute is above one exactly when Datadog's is, but the average comes out higher and can fire sooner. No data until cloud-storage-service sends its metrics to the cluster: ${appMetrics}";
    }
  ];
}
