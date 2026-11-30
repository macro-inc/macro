{ lib, l }:
let
  a = l.prodAlerts;
  search =
    metric: statistic: period:
    ''SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="${metric}" CacheClusterId=prod', '${statistic}', ${toString period})'';
  label = "\${PROP('Dim.CacheClusterId')}";
in
{
  uid = "redis-alerts";
  title = "Redis alerts";
  source = "monitors/redis.ts";
  description = "Prod ElastiCache memory and evictions against each monitor's band, and how long until memory fills.";
  from = "now-24h";
  links = [ (l.dashboard "Prod alerts" "prod-alerts") ];
  rows = [
    {
      title = "Memory";
      panels = [
        {
          title = "Redis memory high";
          description = "Share of maxmemory in use, per prod node: critical above 90 %, warning above 75 %. Grafana's paging rule `redis-memory` reads the five nodes it names; this reads every node with `prod` in its id, as Datadog's `cacheclusterid:*prod*`.";
          unit = "percent";
          targets = [
            (l.cloudwatchMath {
              expression = search "DatabaseMemoryUsagePercentage" "Maximum" 60;
              inherit label;
              period = "60";
            })
          ];
          thresholds = { inherit (a.redis-memory) critical warning; };
          links = [
            {
              title = "Rule redis-memory";
              url = "/alerting/grafana/redis-memory-crit/view";
              targetBlank = false;
            }
          ];
          w = 12;
          status = {
            data = "prod";
            fidelity = "same";
            note = "Same metric and band; every prod node by SEARCH.";
          };
        }
        {
          title = "Redis memory forecast to fill within three days";
          description = "Days until each node reaches 95 % at its rate of change over the last 6 hours; the monitor fires on a forecast reaching 95 % within three days. A line off the top (30 days) is a node whose memory is flat or falling; 0 is a node already at 95 %.";
          unit = "d";
          targets = [
            (l.cloudwatchMath {
              expression = search "DatabaseMemoryUsagePercentage" "Average" 21600;
              inherit label;
              refId = "M";
              hide = true;
              period = "21600";
            })
            (l.cloudwatchMath {
              expression = "RATE(${search "DatabaseMemoryUsagePercentage" "Average" 21600})";
              inherit label;
              refId = "R";
              hide = true;
              period = "21600";
            })
            (l.math "days" "($M < 95) * (($R > 0) * (95 - $M) / ((abs($R) + 1e-12) * 86400) + ($R <= 0) * 999)")
          ];
          thresholds = {
            critical = 3;
            below = true;
          };
          min = 0;
          extra.fieldConfig.defaults = {
            max = 30;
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
    {
      title = "Evictions";
      panels = [
        {
          title = "Redis evicting keys";
          description = "Keys evicted per 10 minutes, per prod node: critical above 1000, warning above 0. Prod caches normally evict nothing.";
          kind = "bars";
          targets = [
            (l.cloudwatchMath {
              expression = search "Evictions" "Sum" 600;
              inherit label;
              period = "600";
            })
          ];
          thresholds = { inherit (a.redis-evictions) critical warning; };
          w = 12;
          status = {
            data = "prod";
            fidelity = "same";
            note = "Same 10-minute sums.";
          };
        }
        {
          title = "Connections and commands";
          description = "Not in Datadog's dashboard: current connections per node, to tell a leak from load.";
          targets = [
            (l.cloudwatchMath {
              expression = search "CurrConnections" "Maximum" 300;
              inherit label;
              period = "300";
            })
          ];
          w = 12;
          status = {
            data = "prod";
            fidelity = "new";
            note = "New.";
          };
        }
      ];
    }
    (l.alertRules ''{service=~"elasticache|macro-cache.*"}'')
  ];
}
