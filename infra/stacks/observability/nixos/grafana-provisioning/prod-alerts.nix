# Prod alert metrics, shared by the rules in alerting.nix and the panels in
# prod-alerts-dashboard.nix so a rule and its graph cannot drift apart.
#
# Most entries become a critical and a warning rule (`<uid>-crit`,
# `<uid>-warn`) and one dashboard panel (`panelId`). Those have a matching
# Datadog monitor in infra/stacks/monitoring/monitors/{macrodb,redis,queues}.ts;
# keep thresholds and windows in sync by hand. Grafana pages for the entries
# marked `pages`, so their Datadog copies only notify.
#
# An entry with `recover` becomes one critical rule with a recovery threshold
# instead: it fires once the window reduced with `reducer` passes `critical`
# (inclusive) and resolves only once the window reduced with `recoverReducer`
# is back past `recover`, so a value hovering at the line neither flaps nor
# repeats. It fires only with a point for each minute of the window but the
# newest. Only macrodb-primary-cpu-saturated has a Datadog copy. An entry's
# `environment` defaults to "prod"; `labels` adds rule labels.
#
# `firesWhen` is "above" or "below": critical fires past `critical`, warning
# fires between `warning` and `critical`. `window` is in seconds; the rule
# reduces it with `reducer` before comparing.
let
  # The CloudWatch query a rule evaluates and its panel draws.
  # A metric with `expression` is a CloudWatch metric math or SEARCH
  # expression instead of one metric's dimensions.
  cloudwatchQuery =
    metric:
    {
      refId = "A";
      id = "a";
      region = "us-east-1";
      inherit (metric) statistic;
      period = "60";
      metricQueryType = 0;
      queryMode = "Metrics";
    }
    // (
      if metric ? expression then
        {
          inherit (metric) expression;
          metricEditorMode = 1;
        }
      else
        {
          inherit (metric) namespace metricName dimensions;
          matchExact = true;
          metricEditorMode = 0;
        }
    );

  rds = metricName: instances: statistic: {
    namespace = "AWS/RDS";
    inherit metricName statistic;
    dimensions.DBInstanceIdentifier = instances;
  };
  bothInstances = [
    "macro-db-prod"
    "macro-db-prod-read-replica"
  ];
  redisNodes = [
    "macro-cache-prod-001"
    "macro-cache-prod-002"
    "email-service-redis-prod-c862c10"
    "calendar-service-redis-prod-aee80d2"
    "connection-gateway-redis-prod-f9d8cd0"
  ];
  redis = metricName: statistic: {
    namespace = "AWS/ElastiCache";
    inherit metricName statistic;
    dimensions.CacheClusterId = redisNodes;
  };
  queueAge = queues: {
    namespace = "AWS/SQS";
    metricName = "ApproximateAgeOfOldestMessage";
    statistic = "Maximum";
    dimensions.QueueName = queues;
  };
  devInstances = [
    "macro-db-dev"
    "macro-db-dev-read-replica"
  ];
  # The service name carries a Pulumi suffix, so a SEARCH finds it; SUM makes
  # one series of each side (CloudWatch divides no arrays) and covers the old
  # and new service while one replaces the other.
  pubsubWorkers =
    metricName: statistic:
    "SUM(SEARCH('{ECS/ContainerInsights,ClusterName,ServiceName} MetricName=\"${metricName}\" ClusterName=\"cloud-storage-cluster-prod\" ServiceName=email-service-pubsub-workers', '${statistic}', 60))";
  workQueues = [
    "email-service-refresh-queue-prod"
    "convert-service-queue-prod"
    "email-service-gmail-webhook-queue-prod"
    "notification-ingress-queue-prod"
  ];
in
{
  inherit cloudwatchQuery;
  dashboardUid = "prod-alerts";

  # Dashboard rows, in order. Panel ids are stable: notification links use them.
  rows = [
    {
      id = 101;
      title = "macrodb";
      alerts = [
        {
          panelId = 1;
          uid = "macrodb-primary-freeable-memory";
          title = "macro-db-prod freeable memory low";
          service = "macro-db-prod";
          pages = true;
          metric = rds "FreeableMemory" [ "macro-db-prod" ] "Average";
          unit = "decbytes";
          window = 900;
          reducer = "mean";
          firesWhen = "below";
          warning = 2000000000;
          critical = 1000000000;
          description = "Freeable memory is {{ humanize $values.B.Value }} bytes. Normal is 7-18 GB; it fell to about 0.45 GB during the October overload. Each connection holds about 14 MB of private memory, so check connection count and swap first.";
          runbook = "macrodb.md#memory";
        }
        {
          panelId = 2;
          uid = "macrodb-replica-freeable-memory";
          title = "macro-db-prod-read-replica freeable memory low";
          service = "macro-db-prod";
          pages = true;
          metric = rds "FreeableMemory" [ "macro-db-prod-read-replica" ] "Average";
          unit = "decbytes";
          window = 900;
          reducer = "mean";
          firesWhen = "below";
          warning = 1500000000;
          critical = 750000000;
          description = "Replica freeable memory is {{ humanize $values.B.Value }} bytes. Normal minimum is about 3 GB. The replica serves GraphQL reads, so memory pressure shows up as slow lists.";
          runbook = "macrodb.md#memory";
        }
        {
          panelId = 3;
          uid = "macrodb-swap";
          title = "macro-db-prod swapping";
          service = "macro-db-prod";
          pages = true;
          metric = rds "SwapUsage" bothInstances "Maximum";
          unit = "decbytes";
          window = 900;
          reducer = "mean";
          firesWhen = "above";
          warning = 2000000000;
          critical = 5000000000;
          description = "{{ $labels.DBInstanceIdentifier }} is using {{ humanize $values.B.Value }} bytes of swap. Normal is under 0.6 GB. Swap above 5 GB preceded both October overloads by hours.";
          runbook = "macrodb.md#memory";
        }
        {
          panelId = 4;
          uid = "macrodb-load";
          title = "macro-db-prod database load above vCPU count";
          service = "macro-db-prod";
          pages = true;
          metric = rds "DBLoadRelativeToNumVCPUs" bothInstances "Average";
          unit = "short";
          window = 900;
          reducer = "mean";
          firesWhen = "above";
          warning = 2;
          critical = 4;
          description = "{{ $labels.DBInstanceIdentifier }} has {{ humanize $values.B.Value }}x as many active sessions as vCPUs. Normal is under 1.3; the October overload reached 8. Look at Performance Insights top waits (locks, IO) and the services holding the most connections.";
          runbook = "macrodb.md#load";
        }
        {
          panelId = 5;
          uid = "macrodb-cpu";
          title = "macro-db-prod CPU high";
          service = "macro-db-prod";
          pages = true;
          metric = rds "CPUUtilization" bothInstances "Average";
          unit = "percent";
          window = 900;
          reducer = "mean";
          firesWhen = "above";
          warning = 70;
          critical = 85;
          description = "{{ $labels.DBInstanceIdentifier }} CPU averaged {{ humanize $values.B.Value }}% over 15 minutes. Normal peaks are about 30%.";
          runbook = "macrodb.md#load";
        }
        {
          panelId = 16;
          uid = "macrodb-primary-cpu-saturated";
          title = "macro-db-prod CPU saturated";
          service = "macro-db-prod";
          metric = rds "CPUUtilization" [ "macro-db-prod" ] "Average";
          unit = "percent";
          window = 300;
          reducer = "min";
          recoverReducer = "max";
          firesWhen = "above";
          critical = 90;
          recover = 80;
          description = "macro-db-prod CPU has been at least {{ humanize $values.B.Value }}% every minute for five minutes. Its one-minute p99 is about 22%; the November 9 overload held 98% for an hour while every other query and mail sync slowed. This notifies early; the 15-minute CPU rule pages if it lasts. Resolves once five minutes stay under 80%.";
          runbook = "macrodb.md#load";
        }
        {
          panelId = 6;
          uid = "macrodb-primary-connections";
          title = "macro-db-prod connections high";
          service = "macro-db-prod";
          pages = true;
          metric = rds "DatabaseConnections" [ "macro-db-prod" ] "Maximum";
          unit = "short";
          window = 600;
          reducer = "mean";
          firesWhen = "above";
          warning = 1700;
          critical = 2200;
          description = "macro-db-prod has {{ humanize $values.B.Value }} connections. Normal 15-minute peaks are about 1,100; max_connections is 3,439. Each connection costs about 14 MB, so this also drains freeable memory.";
          runbook = "macrodb.md#connections";
        }
        {
          panelId = 7;
          uid = "macrodb-replica-connections";
          title = "macro-db-prod-read-replica connections high";
          service = "macro-db-prod";
          metric = rds "DatabaseConnections" [ "macro-db-prod-read-replica" ] "Maximum";
          unit = "short";
          window = 600;
          reducer = "mean";
          firesWhen = "above";
          warning = 550;
          critical = 700;
          description = "The read replica has {{ humanize $values.B.Value }} connections. Normal peaks are about 460.";
          runbook = "macrodb.md#connections";
        }
        {
          panelId = 8;
          uid = "macrodb-replica-lag";
          title = "macro-db-prod-read-replica lagging";
          service = "macro-db-prod";
          pages = true;
          metric = rds "ReplicaLag" [ "macro-db-prod-read-replica" ] "Maximum";
          unit = "s";
          window = 600;
          reducer = "mean";
          firesWhen = "above";
          warning = 60;
          critical = 300;
          description = "The read replica is {{ humanize $values.B.Value }} seconds behind the primary. Normal is under 6 seconds. GraphQL reads use the replica, so users see stale data and missing new items.";
          runbook = "macrodb.md#replica-lag";
        }
        {
          panelId = 9;
          uid = "macrodb-read-latency";
          title = "macro-db-prod disk read latency high";
          service = "macro-db-prod";
          metric = rds "ReadLatency" bothInstances "Average";
          unit = "s";
          window = 900;
          reducer = "mean";
          firesWhen = "above";
          warning = 0.005;
          critical = 0.01;
          description = "{{ $labels.DBInstanceIdentifier }} disk reads take {{ humanize $values.B.Value }} seconds on average. Normal is about 0.6 ms.";
          runbook = "macrodb.md#load";
        }
        {
          panelId = 15;
          uid = "macrodb-io-credits";
          title = "macro-db-prod instance I/O credits draining";
          service = "macro-db-prod";
          metric = rds "EBSIOBalance%" bothInstances "Minimum";
          unit = "percent";
          window = 900;
          reducer = "mean";
          firesWhen = "below";
          warning = 70;
          critical = 40;
          description = "{{ $labels.DBInstanceIdentifier }} has {{ humanize $values.B.Value }}% of its instance I/O credits left (EBSIOBalance%). Normal is 99%. Read plus write IOPS have been above what its instance class sustains; at 0% the instance is held to that baseline, disk reads queue and a replica falls behind. This is not the storage volume (12,000 provisioned IOPS) and not CPU credits.";
          runbook = "macrodb.md#io-credits";
        }
        {
          panelId = 10;
          uid = "macrodb-free-storage";
          title = "macro-db-prod free storage low";
          service = "macro-db-prod";
          pages = true;
          metric = rds "FreeStorageSpace" bothInstances "Minimum";
          unit = "decbytes";
          window = 3600;
          reducer = "min";
          firesWhen = "below";
          warning = 1500000000000;
          critical = 1000000000000;
          description = "{{ $labels.DBInstanceIdentifier }} has {{ humanize $values.B.Value }} bytes of free storage out of 5.37 TB.";
          runbook = "macrodb.md#storage";
        }
      ];
    }
    {
      id = 102;
      title = "Redis";
      alerts = [
        {
          panelId = 11;
          uid = "redis-memory";
          title = "Redis memory high";
          service = "elasticache";
          pages = true;
          metric = redis "DatabaseMemoryUsagePercentage" "Maximum";
          unit = "percent";
          window = 600;
          reducer = "mean";
          firesWhen = "above";
          warning = 75;
          critical = 90;
          description = "{{ $labels.CacheClusterId }} is using {{ humanize $values.B.Value }}% of maxmemory. Keys without a TTL are never evicted under volatile-lru, so at 100% writes fail.";
          runbook = "redis.md#memory";
        }
        {
          panelId = 12;
          uid = "redis-evictions";
          title = "Redis evicting keys";
          service = "elasticache";
          metric = redis "Evictions" "Sum";
          unit = "short";
          window = 600;
          # Thresholds apply to the ten-minute sum; the panel shows per-minute sums.
          reducer = "sum";
          firesWhen = "above";
          warning = 0;
          critical = 1000;
          description = "{{ $labels.CacheClusterId }} evicted {{ humanize $values.B.Value }} keys in 10 minutes. Prod caches normally evict nothing.";
          runbook = "redis.md#memory";
        }
      ];
    }
    {
      id = 103;
      title = "Queues";
      alerts = [
        {
          panelId = 13;
          uid = "sqs-email-backfill-age";
          title = "Email backfill queue falling behind";
          service = "email-service";
          metric = queueAge [ "email-service-backfill-queue-prod" ];
          unit = "s";
          window = 900;
          reducer = "mean";
          firesWhen = "above";
          warning = 3600;
          critical = 10800;
          description = "The oldest message in email-service-backfill-queue-prod is {{ humanize $values.B.Value }} seconds old. Normal peaks are about 50 minutes; new users wait this long for their mailbox to fill.";
          runbook = "queues.md#backlog";
        }
        {
          panelId = 14;
          uid = "sqs-work-queue-age";
          title = "Prod work queue falling behind";
          service = "sqs";
          pages = true;
          metric = queueAge workQueues;
          unit = "s";
          window = 900;
          reducer = "mean";
          firesWhen = "above";
          warning = 1800;
          critical = 7200;
          description = "The oldest message in {{ $labels.QueueName }} is {{ humanize $values.B.Value }} seconds old. These queues normally drain within minutes.";
          runbook = "queues.md#backlog";
        }

        {
          panelId = 17;
          uid = "sqs-gmail-ops-age";
          title = "Gmail operations queue delayed";
          service = "email-service";
          metric = queueAge [
            "email-service-gmail-ops-queue-prod"
            "email-service-gmail-ops-retry-queue-prod"
          ];
          unit = "s";
          window = 300;
          reducer = "min";
          recoverReducer = "max";
          firesWhen = "above";
          critical = 300;
          recover = 120;
          description = "The oldest message in {{ $labels.QueueName }} has been at least {{ humanize $values.B.Value }} seconds old for five minutes. These queues carry archive, read, star and label changes to Gmail and normally hold nothing older than a minute (the retry queue up to three). Users see their changes reach Gmail late. Resolves once five minutes stay under 120 seconds.";
          runbook = "queues.md#gmail-operations";
        }
      ];
    }
    {
      id = 104;
      title = "OpenSearch";
      alerts = [
        {
          panelId = 18;
          uid = "opensearch-search-latency";
          title = "macro-opensearch-prod search latency high";
          service = "opensearch";
          metric = {
            expression = "SEARCH('{AWS/ES,ClientId,DomainName} MetricName=\"SearchLatency\" DomainName=\"macro-opensearch-prod\"', 'Average', 60)";
            statistic = "Average";
          };
          unit = "ms";
          window = 300;
          reducer = "min";
          recoverReducer = "max";
          firesWhen = "above";
          critical = 100;
          recover = 60;
          description = "macro-opensearch-prod shard queries have averaged at least {{ humanize $values.B.Value }} ms every minute for five minutes. Normal is about 4 ms, with a one-minute p99 near 30 ms. Search and unified search are slow for everyone; compare rejected searches on the AWS OpenSearch dashboard to tell a full search queue from slow queries. Resolves once five minutes stay under 60 ms.";
          runbook = "opensearch.md#search-latency";
        }
      ];
    }
    {
      id = 105;
      title = "Email workers";
      alerts = [
        {
          panelId = 19;
          uid = "email-pubsub-workers-capacity";
          title = "Email pub/sub workers below half capacity";
          service = "email-service";
          pages = true;
          metric = {
            expression = "${pubsubWorkers "RunningTaskCount" "Average"} / ${pubsubWorkers "DesiredTaskCount" "Maximum"}";
            statistic = "Average";
          };
          unit = "percentunit";
          window = 300;
          reducer = "mean";
          recoverReducer = "mean";
          firesWhen = "below";
          critical = 0.5;
          recover = 0.9;
          description = "email-service-pubsub-workers ran {{ humanizePercentage $values.B.Value }} of its desired tasks on average over five minutes. Normally every desired task runs. Tasks are dying soon after they start (the November 20 out-of-memory crash loop ran at under half), so Gmail and Outlook sync falls behind. Resolves once the five-minute average is back to 90%. A scale to zero desired tasks has no ratio and stays quiet.";
          runbook = "email-pubsub-workers.md#capacity";
        }
      ];
    }
    {
      id = 106;
      title = "Dev macrodb";
      alerts = [
        {
          panelId = 20;
          uid = "macrodb-dev-freeable-memory";
          title = "macro-db-dev freeable memory exhausted";
          environment = "dev";
          labels.goalert = "notify";
          service = "macro-db-dev";
          metric = rds "FreeableMemory" devInstances "Minimum";
          unit = "bytes";
          window = 300;
          reducer = "max";
          recoverReducer = "min";
          firesWhen = "below";
          critical = 536870912;
          recover = 805306368;
          description = "{{ $labels.DBInstanceIdentifier }} has had at most {{ humanize1024 $values.B.Value }}B freeable memory for five minutes. Normal is 1-5 GiB. In October and November dev instances at this level killed Postgres backends, crash-recovered and broke replication. Resolves once five minutes stay at 768 MiB or more.";
          runbook = "macrodb.md#dev-memory";
        }
        {
          panelId = 21;
          uid = "macrodb-dev-swap";
          title = "macro-db-dev swapping";
          environment = "dev";
          labels.goalert = "notify";
          service = "macro-db-dev";
          metric = rds "SwapUsage" devInstances "Maximum";
          unit = "bytes";
          window = 300;
          reducer = "min";
          recoverReducer = "max";
          firesWhen = "above";
          critical = 1073741824;
          recover = 805306368;
          description = "{{ $labels.DBInstanceIdentifier }} has used at least {{ humanize1024 $values.B.Value }}B of swap for five minutes. Normal is under 120 MiB; it passed 1.7 GiB before the November 24 crash recovery. Resolves once five minutes stay under 768 MiB.";
          runbook = "macrodb.md#dev-memory";
        }
      ];
    }
  ];
}
