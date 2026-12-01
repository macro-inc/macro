{ lib, l }:
let
  a = l.prodAlerts;
  sqs =
    queue: metric: statistic:
    l.cloudwatch {
      namespace = "AWS/SQS";
      inherit metric statistic;
      dimensions.QueueName = queue;
      period = "60";
      label = "\${PROP('Dim.QueueName')}";
    };
  kafka =
    metric: statistic: period:
    ''SEARCH('{AWS/Kafka,"Cluster Name","Consumer Group",Topic} MetricName="${metric}" "Cluster Name"="prod-macro-event-kafka-cluster" NOT Topic="_amazon_msk_canary"', '${statistic}', ${toString period})'';
  kafkaLabel = "\${PROP('Dim.Consumer Group')} \${PROP('Dim.Topic')}";
  cloudwatchProd = note: {
    data = "prod";
    fidelity = "same";
    inherit note;
  };
in
{
  uid = "queue-alerts";
  title = "Queue alerts";
  source = "monitors/queues.ts";
  description = "Prod SQS dead letters and backlogs and Kafka consumer lag on the prod event cluster, against each monitor's band.";
  from = "now-24h";
  links = [ (l.dashboard "Prod alerts" "prod-alerts") ];
  rows = [
    {
      title = "Dead letters";
      panels = [
        {
          title = "Messages landing in a prod dead-letter queue";
          description = "Messages sent to each `*-dlq-prod` queue, summed per 30 minutes (the monitor's window): critical above 50, warning above 0.";
          kind = "bars";
          targets = [
            (l.cloudwatchMath {
              expression = ''SEARCH('{AWS/SQS,QueueName} MetricName="NumberOfMessagesSent" QueueName=dlq-prod', 'Sum', 1800)'';
              label = "\${PROP('Dim.QueueName')}";
              period = "1800";
            })
          ];
          thresholds = {
            critical = 50;
            warning = 0;
          };
          w = 12;
          status = cloudwatchProd "SEARCH over every queue whose name has `dlq-prod`, as Datadog's `queuename:*-dlq-prod`.";
        }
        {
          title = "Messages waiting in prod dead-letter queues";
          description = "Not in Datadog: what is still sitting in each dead-letter queue, so a queue that was redriven shows as drained.";
          targets = [
            (l.cloudwatchMath {
              expression = ''SEARCH('{AWS/SQS,QueueName} MetricName="ApproximateNumberOfMessagesVisible" QueueName=dlq-prod', 'Maximum', 300)'';
              label = "\${PROP('Dim.QueueName')}";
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
    {
      title = "Backlog";
      panels = [
        (l.prodAlert a.sqs-email-backfill-age { w = 6; })
        (l.prodAlert a.sqs-work-queue-age { w = 6; })
        {
          title = "Link maintenance queue falling behind";
          description = "Age of the oldest message in email-service-link-maintenance-queue-prod: critical above 6 hours, warning above 3.";
          unit = "s";
          targets = [
            (sqs "email-service-link-maintenance-queue-prod" "ApproximateAgeOfOldestMessage" "Maximum")
          ];
          thresholds = {
            critical = 21600;
            warning = 10800;
          };
          w = 6;
          status = cloudwatchProd "";
        }
        {
          title = "Email backfill backlog growing abnormally";
          description = "Visible messages in email-service-backfill-queue-prod over the last week, to see an unusual climb against the usual daily shape. Datadog draws an anomaly band here; Grafana has none for CloudWatch.";
          timeFrom = "now-7d";
          targets = [
            (
              sqs "email-service-backfill-queue-prod" "ApproximateNumberOfMessagesVisible" "Maximum"
              // {
                period = "300";
                label = "now";
              }
            )
          ];
          w = 6;
          status = {
            data = "prod";
            fidelity = "approx";
            note = "No anomaly band: CloudWatch's ANOMALY_DETECTION_BAND needs another query's id, which Grafana can't send (each query goes alone). The Datadog monitor stays until a shadow rule covers it.";
          };
        }
      ];
    }
    {
      title = "Kafka consumer lag";
      panels = [
        {
          title = "Kafka consumer far behind";
          description = "Offset lag summed over partitions, per consumer group and topic: critical above 5 million, warning above 2 million.";
          targets = [
            (l.cloudwatchMath {
              expression = kafka "SumOffsetLag" "Maximum" 300;
              label = kafkaLabel;
              period = "300";
            })
          ];
          thresholds = {
            critical = 5000000;
            warning = 2000000;
          };
          legend = "table";
          h = 10;
          status = cloudwatchProd "SEARCH over the prod cluster's groups and topics, the canary topic left out.";
        }
        {
          title = "Kafka consumer has not caught up in a day";
          description = "The lowest summed lag of each day (UTC): above 100 means the group never caught up that day. Datadog's monitor takes the lowest over a rolling 24 hours.";
          kind = "bars";
          targets = [
            (l.cloudwatchMath {
              expression = kafka "SumOffsetLag" "Minimum" 86400;
              label = kafkaLabel;
              period = "86400";
            })
          ];
          thresholds.critical = 100;
          timeFrom = "now-7d";
          legend = "table";
          h = 10;
          status = {
            data = "prod";
            fidelity = "approx";
            note = "Daily minimum (calendar days) for Datadog's rolling 24-hour minimum.";
          };
        }
        {
          title = "Kafka lag on the most-behind partition";
          targets = [
            (l.cloudwatchMath {
              expression = kafka "MaxOffsetLag" "Maximum" 300;
              label = kafkaLabel;
              period = "300";
            })
          ];
          legend = "table";
          h = 10;
          status = cloudwatchProd "";
        }
      ];
    }
    (l.alertRules ''{service=~"sqs|email-service|stripe-inbox"}'')
  ];
}
