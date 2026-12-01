# infra/stacks/monitoring/monitors/compute.ts
{ q, ... }:
let
  extractor = environment: route: {
    monitor = "document-text-extractor-${environment}";
    datadogId = if environment == "prod" then 1291765 else 1291772;
    inherit route environment;
    name = "[${if environment == "prod" then "PROD" else "DEV"}] Document Text Extractor Failing";
    service = "document-text-extractor-${environment}";
    inputs =
      map
        (metricName: {
          id = if metricName == "Errors" then "errors" else "invocations";
          reducer = "sum";
          query = q.cloudwatch {
            namespace = "AWS/Lambda";
            inherit metricName;
            dimensions.FunctionName = [ "document-text-extractor-${environment}" ];
            statistic = "Sum";
          };
        })
        [
          "Errors"
          "Invocations"
        ];
    value = "$errors / $invocations * 100";
    window = 14400;
    delay = 900;
    comparator = ">";
    critical = 80;
    warning = 50;
    translation = "Errors as a share of invocations over four hours. No invocations means no value, which is OK.";
  };
in
{
  source = "monitors/compute.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "lambda-error-count";
      datadogId = 1065393;
      route = "page";
      name = "[PROD] Lambda Increased Error Count";
      environment = "prod";
      service = "lambda";
      inputs = [
        {
          id = "errors";
          reducer = "sum";
          query = q.cloudwatch {
            namespace = "AWS/Lambda";
            metricName = "Errors";
            # Datadog's `(level:prod OR environment:prod) AND NOT
            # functionname:ws-api-gateway-authorizer-lambda-prod`: the
            # functions it evaluated when this was written. CloudWatch has no
            # tags to select by.
            dimensions.FunctionName = [
              "call_recording_preview_handler-prod"
              "dataloss_prevention_handler-prod"
              "document-text-extractor-prod"
              "document-upload-finalizer-lambda-prod"
              "docx-unzip-lambda-prod"
              "docx-upload-job-table-cleanup-lambda-prod"
              "email_refresh_handler-prod"
              "email_scheduled_handler-prod"
              "job-submission-handler-lambda-prod"
              "job-to-dpr-table-cleanup-lambda-prod"
              "job-update-handler-lambda-prod"
              "notification_retention_handler-prod"
              "pdf-preprocess-lambda-prod"
              "search_upload_handler-prod"
              "sha-cleanup-trigger-prod"
              "static-file-service-image-optimizer-prod"
              "ws-connection-init-handler-lambda-prod"
              "ws-ping-response-handler-prod"
            ];
            statistic = "Sum";
          };
        }
      ];
      # `.as_rate()` over Datadog's one-minute points: the hour's errors / 60
      # (Datadog's 59.72 was 3583 errors).
      value = "$errors / 60";
      window = 3600;
      delay = 900;
      comparator = ">";
      critical = 500;
      warning = 100;
      translation = "Errors per function over the hour, divided by 60 as Datadog's `.as_rate()` of a `sum(last_1h)` comes out. The functions are Datadog's tag selection when this was written: a new prod function needs adding here.";
      comparison = "Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: job-update-handler-lambda-prod warned 41 times in both, each episode overlapping one in the other and every Grafana episode starting and ending within a minute of Datadog's; the other 17 functions fired in neither, and neither went critical. Same state in 99.6% of minutes. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.";
    }
    (extractor "prod" "notify")
    (extractor "dev" "silent")
    {
      monitor = "ecs-high-cpu";
      datadogId = 1062688;
      route = "notify";
      name = "[PROD] High cpu usage across ECS Clusters";
      environment = "prod";
      service = "ecs";
      tagLabels.task_name = "Series";
      inputs = [
        {
          id = "cpu";
          reducer = "mean";
          # Every container of every task of a family, as Datadog averages
          # `ecs.fargate.cpu.percent` by `task_name`.
          query = q.metricsInsights {
            sql = ''SELECT AVG(ContainerCpuUtilized) FROM SCHEMA("ECS/ContainerInsights", ClusterName, ContainerName, TaskDefinitionFamily) WHERE ClusterName = 'cloud-storage-cluster-prod' GROUP BY TaskDefinitionFamily'';
          };
        }
      ];
      # CPU units, 1024 to a vCPU, as Datadog's percent of one vCPU.
      value = "$cpu / 10.24";
      window = 300;
      comparator = ">";
      critical = 90;
      warning = 80;
      translation = "Each task family's CPU, the mean over its tasks' containers (the service, the Datadog agent, the log router and, where Container Insights reports it, the Fargate supervisor) in percent of one vCPU, averaged over 5 minutes. Container Insights reports containers only in cloud-storage-cluster-prod: of Datadog's other two clusters, macro-cluster-prod runs one family (macro-gql-service, at most 10.6 in the 15 days to 2026-11-30) that this rule doesn't see, and macroai-cluster-prod-4cbe721 runs none. On 2026-11-30 06:40 UTC the families read within a point of Datadog's one-minute values (email-service-pubsub-workers 13.7 against 14.9, calendar-service 9.9 against 7.9 to 10.1).";
      comparison = "Datadog, 2026-11-15 to 11-30: one warning, agent-harness-service-8410addf at 2026-11-18 18:57 to 18:58 UTC, as its new tasks started: Datadog's 10-second points reached 86.7, and its 5-minute average of a family seen for a minute is that minute. Container Insights' one-minute points of that family peaked at 40.9 then, so this rule doesn't warn there: it averages the start's minute out. Live: not yet run.";
    }
  ];
}
