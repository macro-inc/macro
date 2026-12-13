# infra/stacks/monitoring/monitors/harness-presence.ts
{ q, ... }:
let
  presence = environment: route: {
    monitor = "harness-presence-disagreement-${environment}";
    datadogId = null;
    inherit route environment;
    name = "[${
      if environment == "prod" then "PROD" else "DEV"
    }] Harness presence: machines online but reported offline";
    service = "cloud-storage-service";
    inputs = [
      {
        id = "events";
        query = q.loki ''count(sum by (harness) (count_over_time({service_name="cloud-storage-service", deployment_environment="${environment}"} | telemetry_event="harness_presence_disagreement" [15m])) > 5)'';
      }
    ];
    window = 900;
    comparator = ">";
    critical = 0;
    translation = "Datadog's log query in Loki, per `harness`, and Datadog's `notify_by: *`: the value is how many harnesses are past Datadog's threshold (more than 5 events in 15 minutes), so the rule fires once for all of them rather than once per harness. Datadog searches every service; this reads cloud-storage-service, the only one that logs the event (crates/ai/cloud_agents/harnesses' router, and in Datadog's last week).${
      if environment == "prod" then
        " Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data."
      else
        ""
    }";
  };
in
{
  source = "monitors/harness-presence.ts";
  interval = "1m";
  monitors = [
    (presence "prod" "notify")
    (presence "dev" "silent")
  ];
}
