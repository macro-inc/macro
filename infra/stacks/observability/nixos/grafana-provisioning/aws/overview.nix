# One screen for "is AWS healthy?": the signal from each AWS dashboard that
# goes wrong first, each panel linking to its dashboard.
{ lib, aws }:
let
  inherit (aws)
    panel
    search
    dim
    open
    ;
  shortNames = [ (aws.renameByRegex "^(?:[A-Z] )?(.+)-[0-9a-f]{7}$" "$1") ];
  tgNames = [ (aws.renameByRegex "^(?:[A-Z] )?targetgroup/([^/]+)/.*$" "$1") ];
  tg = "AWS/ApplicationELB,LoadBalancer,TargetGroup";
  insights = "ECS/ContainerInsights,ClusterName,ServiceName";
in
aws.dashboard {
  uid = "aws-overview";
  title = "AWS overview";
  description = "The first signals to go wrong across ECS, load balancers, queues, Kafka, databases and Lambda, from CloudWatch. Each panel's link opens its AWS dashboard with the same environment, filter and time.";
  rows = [
    {
      title = "Services (ECS)";
      panels = [
        (panel {
          title = "CPU, busiest task";
          description = "AWS/ECS CPUUtilization Maximum per service.";
          schema = "AWS/ECS,ClusterName,ServiceName";
          metric = "CPUUtilization";
          stat = "Maximum";
          label = dim "ServiceName";
          unit = "percent";
          thresholds = aws.warnCrit 80 90;
          transformations = shortNames;
          links = open "aws-ecs" "ECS services";
        })
        (panel {
          title = "Memory, fullest task";
          description = "AWS/ECS MemoryUtilization Maximum per service. Tasks are killed at 100%.";
          schema = "AWS/ECS,ClusterName,ServiceName";
          metric = "MemoryUtilization";
          stat = "Maximum";
          label = dim "ServiceName";
          unit = "percent";
          thresholds = aws.warnCrit 80 90;
          transformations = shortNames;
          links = open "aws-ecs" "ECS services";
        })
        (aws.timeseries {
          title = "Tasks short of desired";
          description = "Container Insights DesiredTaskCount minus RunningTaskCount per service (Container Insights clusters).";
          min = 0;
          transformations = shortNames;
          links = open "aws-ecs" "ECS services";
          targets = [
            (search {
              schema = insights;
              metric = "DesiredTaskCount";
              stat = "Average";
              label = dim "ServiceName";
              refId = "A";
              hide = true;
            })
            (search {
              schema = insights;
              metric = "RunningTaskCount";
              stat = "Average";
              label = dim "ServiceName";
              refId = "B";
              hide = true;
            })
            (aws.math "C" "$A - $B")
          ];
        })
      ];
    }
    {
      title = "Traffic (load balancers)";
      panels = [
        (panel {
          title = "Requests";
          description = "RequestCount per second per target group.";
          schema = tg;
          metric = "RequestCount";
          stat = "Sum";
          per = "second";
          unit = "reqps";
          label = dim "TargetGroup";
          transformations = tgNames;
          links = open "aws-load-balancers" "Load balancers";
        })
        (panel {
          title = "Target 5xx";
          description = "HTTPCode_Target_5XX_Count per minute per target group.";
          schema = tg;
          metric = "HTTPCode_Target_5XX_Count";
          stat = "Sum";
          per = "minute";
          label = dim "TargetGroup";
          transformations = tgNames;
          links = open "aws-load-balancers" "Load balancers";
        })
        (panel {
          title = "Response time p99";
          description = "TargetResponseTime p99 per target group.";
          schema = tg;
          metric = "TargetResponseTime";
          stat = "p99";
          unit = "s";
          label = dim "TargetGroup";
          thresholds = aws.warnCrit 1 3;
          transformations = tgNames;
          links = open "aws-load-balancers" "Load balancers";
        })
      ];
    }
    {
      title = "Async work (SQS, Kafka, Lambda)";
      panels = [
        (panel {
          title = "Oldest queued message";
          description = "SQS ApproximateAgeOfOldestMessage Maximum per work queue (dead-letter queues excluded).";
          schema = "AWS/SQS,QueueName";
          metric = "ApproximateAgeOfOldestMessage";
          stat = "Maximum";
          terms = "NOT dlq";
          period = 300;
          unit = "s";
          label = dim "QueueName";
          links = open "aws-sqs" "SQS queues";
        })
        (panel {
          title = "Messages in dead-letter queues";
          description = "SQS ApproximateNumberOfMessagesVisible Maximum on *-dlq queues: messages that failed every retry and wait to be redriven or dropped.";
          schema = "AWS/SQS,QueueName";
          metric = "ApproximateNumberOfMessagesVisible";
          stat = "Maximum";
          terms = "dlq";
          period = 300;
          label = dim "QueueName";
          links = open "aws-sqs" "SQS queues";
        })
        (panel {
          title = "Kafka consumers, time to catch up";
          description = "MSK EstimatedMaxTimeLag per consumer group and topic: the estimated seconds to drain the worst partition's lag.";
          schema = "AWS/Kafka,\"Cluster Name\",\"Consumer Group\",Topic";
          metric = "EstimatedMaxTimeLag";
          stat = "Maximum";
          terms = "NOT canary";
          unit = "s";
          label = "${dim "Consumer Group"} ${dim "Topic"}";
          links = open "aws-kafka" "MSK (Kafka)";
        })
        (panel {
          title = "Lambda errors";
          description = "Errors per minute per function.";
          schema = "AWS/Lambda,FunctionName";
          metric = "Errors";
          stat = "Sum";
          per = "minute";
          label = dim "FunctionName";
          links = open "aws-lambda" "Lambda";
        })
        (panel {
          title = "Lambda throttles";
          description = "Throttles per minute per function.";
          schema = "AWS/Lambda,FunctionName";
          metric = "Throttles";
          stat = "Sum";
          per = "minute";
          label = dim "FunctionName";
          links = open "aws-lambda" "Lambda";
        })
        (panel {
          title = "Lambda duration p99";
          description = "Duration p99 per function.";
          schema = "AWS/Lambda,FunctionName";
          metric = "Duration";
          stat = "p99";
          unit = "ms";
          label = dim "FunctionName";
          links = open "aws-lambda" "Lambda";
        })
      ];
    }
    {
      title = "Data stores";
      panels = [
        (panel {
          title = "RDS CPU";
          description = "CPUUtilization per instance.";
          schema = "AWS/RDS,DBInstanceIdentifier";
          metric = "CPUUtilization";
          stat = "Average";
          unit = "percent";
          label = dim "DBInstanceIdentifier";
          thresholds = aws.warnCrit 70 85;
          links = open "aws-rds" "RDS";
        })
        (panel {
          title = "RDS connections";
          description = "DatabaseConnections Maximum per instance.";
          schema = "AWS/RDS,DBInstanceIdentifier";
          metric = "DatabaseConnections";
          stat = "Maximum";
          label = dim "DBInstanceIdentifier";
          links = open "aws-rds" "RDS";
        })
        (panel {
          title = "ElastiCache memory used";
          description = "DatabaseMemoryUsagePercentage Maximum per node.";
          schema = "AWS/ElastiCache,CacheClusterId";
          metric = "DatabaseMemoryUsagePercentage";
          stat = "Maximum";
          unit = "percent";
          label = dim "CacheClusterId";
          thresholds = aws.warnCrit 80 90;
          links = open "aws-elasticache" "ElastiCache";
        })
        (panel {
          title = "ElastiCache engine CPU";
          description = "EngineCPUUtilization Maximum per node.";
          schema = "AWS/ElastiCache,CacheClusterId";
          metric = "EngineCPUUtilization";
          stat = "Maximum";
          unit = "percent";
          label = dim "CacheClusterId";
          thresholds = aws.warnCrit 80 90;
          links = open "aws-elasticache" "ElastiCache";
        })
        (panel {
          title = "OpenSearch JVM memory pressure";
          description = "JVMMemoryPressure Maximum per domain.";
          schema = "AWS/ES,ClientId,DomainName";
          metric = "JVMMemoryPressure";
          stat = "Maximum";
          unit = "percent";
          label = dim "DomainName";
          thresholds = aws.warnCrit 75 92;
          links = open "aws-opensearch" "OpenSearch";
        })
        (panel {
          title = "DynamoDB throttled requests";
          description = "ThrottledRequests per minute per table and operation; empty while nothing is throttled.";
          schema = "AWS/DynamoDB,Operation,TableName";
          metric = "ThrottledRequests";
          stat = "Sum";
          per = "minute";
          label = "${dim "TableName"} ${dim "Operation"}";
          links = open "aws-dynamodb" "DynamoDB";
        })
      ];
    }
  ];
}
