# infra/stacks/monitoring/monitors/computer-capacity.ts
{ q, appMetrics, ... }:
let
  sold =
    scope: by:
    let
      gauge =
        name:
        ''max${by} (computer_capacity_${name}{deployment_environment="prod", scope="${scope}", resource="sold_units"})'';
    in
    "avg_over_time((100 * ${gauge "allocated"} / ${gauge "total"})[15m:1m])";
  capacity =
    scope: by: attrs:
    {
      monitor = "computer-${scope}-capacity";
      datadogId = null;
      route = "notify";
      environment = "prod";
      service = "agent-harness-service";
      inputs = [
        {
          id = "sold";
          query = q.prometheus (sold scope by);
        }
      ];
      window = 900;
      comparator = ">=";
      critical = 85;
      warning = 70;
      noData = "KeepLast";
    }
    // attrs;
in
{
  source = "monitors/computer-capacity.ts";
  interval = "1m";
  monitors = [
    (capacity "fleet" "" {
      name = "[PROD] Computer fleet nearly sold out";
      translation = "Units computers hold as a percentage of the units the fleet can sell, averaged over 15 minutes at one-minute steps, from the gauges agent-harness-service's computer operator records. ${appMetrics}";
    })
    (capacity "host" " by (host_id, host)" {
      name = "[PROD] Computer host nearly sold out";
      translation = "The same per host. ${appMetrics}";
    })
  ];
}
