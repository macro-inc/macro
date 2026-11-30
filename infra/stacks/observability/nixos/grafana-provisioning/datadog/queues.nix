# infra/stacks/monitoring/monitors/queues.ts
{ q, ... }:
let
  # Every consumer group and topic of the prod cluster but MSK's canary, each
  # a series labelled `<group> <topic>`.
  offsetLag = statistic: period: {
    expression = "SEARCH('{AWS/Kafka,\"Cluster Name\",\"Consumer Group\",Topic} MetricName=\"SumOffsetLag\" \"Cluster Name\"=\"prod-macro-event-kafka-cluster\" NOT Topic=\"__amazon_msk_canary\"', '${statistic}', ${toString period})";
    label = "\${PROP('Dim.Consumer Group')} \${PROP('Dim.Topic')}";
  };
  backlog = "SEARCH('{AWS/SQS,QueueName} MetricName=\"ApproximateNumberOfMessagesVisible\" QueueName=\"email-service-backfill-queue-prod\"', 'Average', 300)";
  prodAlerts = "The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query:";
in
{
  source = "monitors/queues.ts";
  interval = "5m";
  monitors = [
    {
      monitor = "kafka-consumer-not-caught-up";
      datadogId = null;
      route = "notify";
      name = "[PROD] Kafka consumer has not caught up in a day";
      environment = "prod";
      service = "kafka";
      inputs = [
        {
          id = "lag";
          reducer = "min";
          query = q.cloudwatchMath (offsetLag "Minimum" 300);
        }
        {
          # The day's first hour: a series with no points there has no value
          # (KeepLast inputs reduce an empty window to none).
          id = "first";
          reducer = "min";
          window = 3600;
          endsBefore = 82800;
          query = q.cloudwatchMath (offsetLag "Minimum" 300);
        }
        {
          # How many of the day's hours have a point.
          id = "hours";
          reducer = "count";
          query = q.cloudwatchMath (offsetLag "Minimum" 3600);
        }
      ];
      # Datadog's `requireFullWindow: true`: a point in the day's first hour
      # and at most 3 of its 24 hours without one. A series without a point
      # in the first hour has no value, so it keeps its state; one with more
      # than 3 empty hours reads as caught up.
      value = "($lag + 0 * $first) * ($hours >= 21)";
      window = 86400;
      comparator = ">";
      critical = 100;
      noData = "KeepLast";
      translation = "The smallest five-minute minimum of each group and topic's offset lag over the day: above 100 means it never got within 100 messages of the head all day. As Datadog's `requireFullWindow: true`, a group and topic is judged only on a full day: with a point in its first hour (so a new group can't fire before it has been behind for a day) and at most 3 hours without one. Datadog keeps the last state when the day isn't full; this rule does so for a day without a point in its first hour, and reads one with more than 3 empty hours as caught up.";
    }
    {
      monitor = "kafka-consumer-lag-high";
      datadogId = null;
      route = "notify";
      name = "[PROD] Kafka consumer far behind";
      environment = "prod";
      service = "kafka";
      inputs = [
        {
          id = "lag";
          reducer = "mean";
          query = q.cloudwatchMath (offsetLag "Maximum" 60);
        }
      ];
      window = 900;
      comparator = ">";
      critical = 5000000;
      warning = 2000000;
      noData = "KeepLast";
      translation = "Each group and topic's offset lag, its per-minute maximum averaged over 15 minutes.";
    }
    {
      monitor = "sqs-dlq-inflow";
      datadogId = 23404603;
      route = "notify";
      name = "[PROD] Messages landing in a prod dead-letter queue";
      environment = "prod";
      service = "sqs";
      inputs = [
        {
          id = "sent";
          reducer = "sum";
          query = q.cloudwatchMath {
            # `dlq` and `prod` as name tokens: every queue ending `-dlq-prod`
            # and the four ending `-dlq-prod.fifo`.
            expression = "SEARCH('{AWS/SQS,QueueName} MetricName=\"NumberOfMessagesSent\" QueueName=dlq QueueName=prod', 'Sum', 60)";
            label = "\${PROP('Dim.QueueName')}";
          };
        }
      ];
      window = 1800;
      comparator = ">";
      critical = 50;
      warning = 0;
      translation = "Messages sent to each prod dead-letter queue in 30 minutes: the 31 named `*-dlq-prod`, as Datadog's `queuename:*-dlq-prod`, and also the four FIFO ones (`*-dlq-prod.fifo`), which Datadog's pattern misses.";
    }
    {
      monitor = "sqs-email-backfill-age";
      datadogId = 23404611;
      route = "notify";
      name = "[PROD] Email backfill queue falling behind";
      status = "in-grafana";
      grafanaRules = [
        "sqs-email-backfill-age-crit"
        "sqs-email-backfill-age-warn"
      ];
      reason = "${prodAlerts} `ApproximateAgeOfOldestMessage` Maximum of email-service-backfill-queue-prod, averaged over 15 minutes, warning above 3600 and critical above 10800 seconds. It notifies, as Datadog's does.";
    }
    {
      monitor = "sqs-work-queue-age";
      datadogId = 23404605;
      route = "notify";
      name = "[PROD] Prod work queue falling behind";
      status = "in-grafana";
      grafanaRules = [
        "sqs-work-queue-age-crit"
        "sqs-work-queue-age-warn"
      ];
      reason = "${prodAlerts} `ApproximateAgeOfOldestMessage` Maximum of the same five queues, averaged over 15 minutes, warning above 1800 and critical above 7200 seconds. Grafana pages on critical; Datadog's copy only notifies.";
    }
    {
      monitor = "sqs-link-maintenance-age";
      datadogId = null;
      route = "notify";
      name = "[PROD] Link maintenance queue falling behind";
      environment = "prod";
      service = "email-service";
      inputs = [
        {
          id = "age";
          reducer = "mean";
          query = q.cloudwatch {
            namespace = "AWS/SQS";
            metricName = "ApproximateAgeOfOldestMessage";
            dimensions.QueueName = [ "email-service-link-maintenance-queue-prod" ];
            statistic = "Maximum";
          };
        }
      ];
      window = 900;
      comparator = ">";
      critical = 21600;
      warning = 10800;
      noData = "KeepLast";
      translation = "The same CloudWatch metric, averaged over 15 minutes.";
    }
    {
      monitor = "sqs-email-backfill-backlog-anomaly";
      datadogId = 23404602;
      route = "notify";
      name = "[PROD] Email backfill backlog growing abnormally";
      environment = "prod";
      service = "email-service";
      inputs = [
        {
          id = "recent";
          reducer = "min";
          query = q.cloudwatchMath { expression = backlog; };
        }
        {
          id = "mean";
          reducer = "mean";
          window = 86400;
          endsBefore = 1800;
          query = q.cloudwatchMath { expression = backlog; };
        }
        {
          id = "square";
          reducer = "mean";
          window = 86400;
          endsBefore = 1800;
          query = q.cloudwatchMath { expression = "${backlog}^2"; };
        }
        {
          # Datadog's 15-minute recovery window.
          id = "peak";
          reducer = "max";
          window = 900;
          query = q.cloudwatchMath { expression = backlog; };
        }
      ];
      # How many standard deviations of the day before the last half hour's
      # lowest point is above that day's mean (+1 keeps a flat day finite).
      value = "($recent - $mean) / (($square - $mean * $mean + 1) ** 0.5)";
      # The same for the last 15 minutes' highest point: the rule resolves
      # once no point of those 15 minutes is outside the band.
      recovery = "($peak - $mean) / (($square - $mean * $mean + 1) ** 0.5)";
      window = 1800;
      comparator = ">=";
      critical = 3;
      noData = "KeepLast";
      translation = "Datadog's `anomalies(…, 'agile', 3)` with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the mean of the day before the window, which every five-minute point of the last 30 minutes that has data must clear (Datadog's `requireFullWindow` is off too). Once firing, it resolves when no point of the last 15 minutes is outside the band, Datadog's 15-minute recovery window. Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise.";
    }
  ];
}
