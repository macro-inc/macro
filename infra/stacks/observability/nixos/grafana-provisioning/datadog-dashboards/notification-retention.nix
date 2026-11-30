{ lib, l }:
let
  # The independent consumer runs inside cloud-storage-service (and the
  # notification service); Datadog searched every service. The event's
  # fields arrive two ways: ECS's Alloy forwards the JSON line as the body
  # (parsed by `json`), and OTLP log export sends the message as the body
  # with the fields as structured metadata (where `json` fails, harmlessly).
  health = ''{service_name=~"cloud-storage-service|document_storage_service|notification-service|notification_service"} |~ "notification[_ ]consumer[_ ]health" | json | drop __error__, __error_details__ | telemetry_event="notification_consumer_health"'';
  # The sweep is the notification-retention Lambda.
  sweep = ''{service_name=~"notification-retention|notification_retention_handler"} |= "notification retention sweep complete"'';
  logs = {
    data = "dev";
    fidelity = "same";
    note = "Same log events, from the JSON line or OTLP structured metadata; dev's consumers report here.";
  };
  sweepLogs = {
    data = "none";
    fidelity = "same";
    note = "Same log event. The sweep Lambda's logs reach Datadog through the CloudWatch Logs to Firehose path (its Datadog extension's log collection is off), not Loki, so this stays empty until the Lambda's logs are shipped to Loki.";
  };
in
{
  uid = "notification-retention";
  title = "Notification retention rollout";
  source = "monitors/notification-retention.ts";
  description = "The notification consumer's partition backlog and health reports, what the retention sweeps deleted, and MacroDB CPU, dev and prod together, for the retention rollout.";
  from = "now-24h";
  links = [
    (l.logs "Consumer health events" health)
    (l.logs "Completed sweeps" sweep)
  ];
  rows = [
    {
      title = "Rollout";
      panels = [
        {
          title = "Maximum partition offset backlog, per consumer";
          description = "The largest partition backlog each healthy consumer reported, per environment and instance.";
          targets = [
            (l.loki "{{deployment_environment}} {{consumer_instance}}" ''max by (deployment_environment, consumer_instance) (max_over_time(${health} | consumer_health="healthy" | unwrap max_offset_backlog [$__interval]))'')
          ];
          interval = "5m";
          w = 12;
          status = logs;
        }
        {
          title = "Consumer health events (missing is not zero lag)";
          kind = "bars";
          targets = [
            (l.loki "{{deployment_environment}} {{consumer_health}}" "sum by (deployment_environment, consumer_health) (count_over_time(${health} [$__interval]))")
          ];
          interval = "5m";
          w = 12;
          status = logs;
        }
        {
          title = "Committed parent deletions reported by completed sweeps";
          kind = "bars";
          targets = [
            (l.loki "{{deployment_environment}}" "sum by (deployment_environment) (sum_over_time(${sweep} | unwrap deleted [$__interval]))")
          ];
          interval = "1h";
          w = 12;
          status = sweepLogs;
        }
        {
          title = "MacroDB CPU during rollout";
          unit = "percent";
          targets = [
            (l.cloudwatch {
              namespace = "AWS/RDS";
              metric = "CPUUtilization";
              dimensions.DBInstanceIdentifier = [
                "macro-db-dev"
                "macro-db-prod"
              ];
              statistic = "Maximum";
              period = "300";
              label = "\${PROP('Dim.DBInstanceIdentifier')}";
            })
          ];
          w = 12;
          status = {
            data = "prod";
            fidelity = "same";
            note = "Same CloudWatch metric for both instances.";
          };
        }
      ];
    }
  ];
}
