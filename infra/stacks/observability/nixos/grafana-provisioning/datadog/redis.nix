# infra/stacks/monitoring/monitors/redis.ts
{ linearForecast, ... }:
let
  prodAlerts = "The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), on the five prod nodes listed there; Datadog's `cacheclusterid:*prod*` would also take a prod node added later.";
in
{
  source = "monitors/redis.ts";
  interval = "1m";
  monitors = [
    (
      linearForecast {
        # Hourly means of every prod cache node (`prod` in its id, as
        # Datadog's `cacheclusterid:*prod*`), each a series labelled with
        # its node.
        expression = "SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName=\"DatabaseMemoryUsagePercentage\" CacheClusterId=prod', 'Average', 3600)";
        label = "\${PROP('Dim.CacheClusterId')}";
        hours = 72;
        toward = "up";
      }
      // {
        monitor = "redis-memory-forecast";
        datadogId = 23404600;
        route = "notify";
        name = "[PROD] Redis memory forecast to fill within three days";
        environment = "prod";
        service = "elasticache";
        interval = "5m";
        comparator = ">=";
        critical = 95;
        translation = "Datadog's linear forecast of each node's hourly mean (its `max:` is across a node's series, of which there is one, and its forecast rolls each hour up by the mean), a line fitted to the last week, at its highest in the next three days plus one deviation, the top of Datadog's band. The band is one standard deviation of the week's points around the line; Datadog doesn't document how it sizes its band, and its `model='default'` may also refit after a level shift, where this is a plain least-squares fit.";
      }
    )
    {
      monitor = "redis-memory";
      datadogId = 23404601;
      route = "notify";
      name = "[PROD] Redis memory high";
      status = "in-grafana";
      grafanaRules = [
        "redis-memory-crit"
        "redis-memory-warn"
      ];
      reason = "${prodAlerts} The same query: each node's `DatabaseMemoryUsagePercentage` Maximum, averaged over 10 minutes, warning above 75 and critical above 90. Grafana pages on critical; Datadog's copy only notifies.";
    }
    {
      monitor = "redis-evictions";
      datadogId = 23404599;
      route = "notify";
      name = "[PROD] Redis evicting keys";
      status = "in-grafana";
      grafanaRules = [
        "redis-evictions-crit"
        "redis-evictions-warn"
      ];
      reason = "${prodAlerts} The same query: each node's `Evictions` summed over 10 minutes, warning above 0 and critical above 1000. It notifies, as Datadog's does.";
    }
  ];
}
