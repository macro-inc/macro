# infra/stacks/monitoring/monitors/notification-retention.ts
{ lib, q, ... }:
let
  ids = {
    prod = {
      backlog = 23404564;
      health = 23404553;
      heartbeat = 23404567;
      deletion = 23404554;
    };
    dev = {
      backlog = 23404566;
      health = 23404568;
      heartbeat = 23404571;
      deletion = 23404565;
    };
  };
  # What running beside Datadog has shown so far.
  compared =
    let
      week = "Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).";
      none =
        service: datadog:
        "None yet: prod's ${service} logs aren't in Loki. Datadog ${datadog} in its last 15 days.";
    in
    {
      prod = {
        backlog = none "cloud-storage-service" "has no event for it";
        health = none "cloud-storage-service" "has no event for it";
        heartbeat = none "cloud-storage-service" "has been in Alert throughout";
        deletion = none "notification-service" "has no event for it";
      };
      dev = {
        backlog = week;
        health = week;
        heartbeat = week;
        deletion = "Replay on dev's logs: both of Datadog's episodes in its last 15 days match to the minute (2026-11-22 08:37 to 08:42 and 11-25 03:38 to 03:43 UTC).";
      };
    };
  # The consumer's health records. Datadog searches every service; only
  # cloud-storage-service runs the consumer (in Datadog's last week too).
  consumer =
    environment: ''{service_name="cloud-storage-service", deployment_environment="${environment}"}'';
  health = environment: ''${consumer environment} | telemetry_event="notification_consumer_health"'';
  arrives =
    environment:
    if environment == "prod" then
      " Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data."
    else
      " Validated on dev's logs.";
  monitorsIn =
    environment: route:
    let
      common = {
        inherit route environment;
        service = "cloud-storage-service";
      };
      label = "[${lib.toUpper environment}] Notification";
      healthy = ''${health environment} | consumer_health="healthy"'';
    in
    map (monitor: common // monitor) [
      {
        monitor = "notification-consumer-backlog-${environment}";
        datadogId = ids.${environment}.backlog;
        comparison = compared.${environment}.backlog;
        name = "${label} consumer: application backlog high";
        inputs = [
          {
            id = "backlog";
            # The mean over each instance's healthy records with a numeric
            # backlog, as Datadog's `rollup("avg", "@max_offset_backlog")`
            # averages the records that have the measure.
            query =
              let
                measured = ''${healthy} | max_offset_backlog=~"[-+]?[0-9]+(\\.[0-9]+)?([eE][-+]?[0-9]+)?"'';
              in
              q.loki ''sum by (consumer_instance) (sum_over_time(${measured} | unwrap max_offset_backlog | __error__="" [5m])) / sum by (consumer_instance) (count_over_time(${measured} [5m]))'';
          }
        ];
        window = 300;
        comparator = ">";
        critical = 1000;
        warning = 100;
        translation = "Datadog's log query in Loki, per `consumer_instance`.${arrives environment}";
      }
      {
        monitor = "notification-consumer-health-${environment}";
        datadogId = ids.${environment}.health;
        comparison = compared.${environment}.health;
        name = "${label} consumer: telemetry stale or unavailable";
        inputs = [
          {
            id = "records";
            query = q.loki ''sum by (consumer_instance) (count_over_time(${health environment} | consumer_health=~"stale|unavailable|disconnected" [5m]))'';
          }
        ];
        window = 300;
        comparator = ">";
        critical = 0;
        translation = "Datadog's log query in Loki, per `consumer_instance`.${arrives environment}";
      }
      {
        monitor = "notification-consumer-heartbeat-${environment}";
        # Datadog mutes prod's with an open-ended downtime
        # (`notification-consumer-heartbeat-prod-downtime`) until the
        # consumer's health records reach prod, so it sends nothing there.
        route = if environment == "prod" then "silent" else route;
        datadogId = ids.${environment}.heartbeat;
        comparison = compared.${environment}.heartbeat;
        name = "${label} consumer: no telemetry";
        inputs = [
          {
            id = "records";
            # No records is 0, as in Datadog, but only while
            # cloud-storage-service's logs reach Loki at all.
            query = q.loki "(sum(count_over_time(${health environment} [5m])) or vector(0)) and on() (sum(count_over_time(${consumer environment} [5m])) > 0)";
          }
        ];
        window = 300;
        comparator = "<";
        critical = 1;
        translation = "Datadog's log query in Loki, where no record counts as 0 as it does in Datadog, but only while cloud-storage-service's ${environment} logs reach Loki; without them the rule has no data instead of firing.${
          lib.optionalString (environment == "prod")
            " Datadog's monitor has been in Alert throughout: prod's cloud-storage-service logs no consumer health records (none in Datadog's last week), so once its prod logs reach Loki this rule fires too, as Datadog's does."
        }";
      }
      {
        monitor = "notification-delete-publication-${environment}";
        datadogId = ids.${environment}.deletion;
        comparison = compared.${environment}.deletion;
        name = "${label} deletion: realtime publication failed";
        inputs = [
          {
            id = "lines";
            query = q.loki ''sum(count_over_time({service_name="notification-service", deployment_environment="${environment}"} |~ "${
              q.words [ "failed to publish notification delete realtime update" ]
            }" [5m]))'';
          }
        ];
        window = 300;
        comparator = ">";
        critical = 0;
        translation = "Datadog's log query in Loki. Datadog searches every service; this reads notification-service, which runs the events listener that logs it (and the only one in Datadog's last week).${
          if environment == "prod" then
            " Prod logs reach Loki when notification-service's prod sending is turned on; until then this rule has no data."
          else
            ""
        }";
      }
    ];
in
{
  source = "monitors/notification-retention.ts";
  interval = "1m";
  monitors =
    monitorsIn "prod" "notify"
    ++ monitorsIn "dev" "silent"
    ++ [
      {
        monitor = "notification-retention-telemetry-export";
        datadogId = 23404556;
        route = "notify";
        name = "Notification retention: trace flush failed";
        status = "not-ported";
        reason = "notification_retention_handler is a Lambda: its logs go to CloudWatch Logs (and from there to Datadog), not to Loki. Grafana's CloudWatch datasource could query them with Logs Insights, but the role it uses (`infra/k8s/observability/aws/modules/pod-identity.nix`) has no `logs:StartQuery`; adding it is a change to the cluster's AWS stack (OpenTofu), which needs an apply.";
      }
    ];
}
